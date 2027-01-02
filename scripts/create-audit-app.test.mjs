import assert from "node:assert/strict";
import { createVerify, generateKeyPairSync } from "node:crypto";
import { request } from "node:http";
import { test } from "node:test";

import {
  appJwt,
  appName,
  ensureEnvironment,
  parseRepository,
  serveManifest,
  waitForInstallation,
} from "./create-audit-app.mjs";

const { privateKey, publicKey } = generateKeyPairSync("rsa", {
  modulusLength: 2048,
  privateKeyEncoding: { type: "pkcs1", format: "pem" },
  publicKeyEncoding: { type: "spki", format: "pem" },
});

function fakeGh(responses = {}) {
  const calls = [];
  const gh = async (args, input) => {
    calls.push({ args, input });
    return JSON.stringify(responses[args[1]] ?? {});
  };
  return { gh, calls };
}

const json = (status, body) => ({ ok: status < 300, status, json: async () => body });

async function start(gh, fetchImpl, organization = false) {
  const server = await serveManifest({
    owner: "acme",
    repo: "api",
    organization,
    gh,
    fetch: fetchImpl,
  });
  const html = await (await fetch(server.url)).text();
  const state = /\?state=([0-9a-f]+)"/.exec(html)[1];
  return { server, html, state, callback: (query) => fetch(`${server.url}callback?${query}`) };
}

test("repository and App names are validated", () => {
  assert.deepEqual(parseRepository("jaoppb/tools"), { owner: "jaoppb", repo: "tools" });
  assert.throws(() => parseRepository("tools"));
  assert.throws(() => parseRepository("a/b/c"));
  assert.equal(appName("tools"), "tools-repo-audit");
  assert.throws(() => appName("a".repeat(30)), /34 characters/);
});

test("the page posts a private, least-privilege manifest", async () => {
  const { server, html } = await start(fakeGh().gh, fetch);
  server.close();
  assert.match(html, /action="https:\/\/github\.com\/settings\/apps\/new\?state=/);
  const value = /name="manifest" value="([^"]+)"/.exec(html)[1];
  const manifest = JSON.parse(value.replace(/&#(\d+);/g, (_, n) => String.fromCharCode(n)));
  assert.equal(manifest.name, "api-repo-audit");
  assert.equal(manifest.public, false);
  assert.deepEqual(manifest.default_permissions, { administration: "write", metadata: "read" });
  assert.equal(manifest.redirect_url, `${server.url}callback`);
  assert.equal(manifest.hook_attributes, undefined);
});

test("an organization repository creates the App under the organization", async () => {
  const { server, html } = await start(fakeGh().gh, fetch, true);
  server.close();
  assert.match(html, /github\.com\/organizations\/acme\/settings\/apps\/new/);
});

test("the callback stores both secrets on stdin and never shows the key", async () => {
  const { gh, calls } = fakeGh();
  const urls = [];
  const conversion = async (url) => {
    urls.push(url);
    return json(201, { slug: "api-repo-audit", client_id: "Iv1.abc", pem: privateKey });
  };
  const { server, state, callback } = await start(gh, conversion);
  const response = await callback(`code=c0de&state=${state}`);
  const html = await response.text();
  const app = await server.done;
  assert.equal((await callback(`code=c0de&state=${state}`)).status, 400, "single use");
  server.close();

  assert.equal(response.status, 200);
  assert.ok(!html.includes("PRIVATE KEY"));
  assert.match(html, /apps\/api-repo-audit\/installations\/new/);
  assert.equal(app.clientId, "Iv1.abc");
  assert.deepEqual(urls, ["https://api.github.com/app-manifests/c0de/conversions"]);
  const target = ["--repo", "acme/api", "--env", "repo-audit"];
  assert.deepEqual(calls, [
    { args: ["secret", "set", "AUDIT_APP_CLIENT_ID", ...target], input: "Iv1.abc" },
    { args: ["secret", "set", "AUDIT_APP_PRIVATE_KEY", ...target], input: privateKey },
  ]);
});

test("a wrong state or a foreign Host is refused before anything is stored", async () => {
  const { gh, calls } = fakeGh();
  const { server, state, callback } = await start(gh, async () => assert.fail("converted"));
  assert.equal((await callback("code=c0de&state=forged")).status, 400);
  assert.equal((await callback(`code=../x&state=${state}`)).status, 400);
  const foreign = await new Promise((resolve) => {
    request(server.url, { headers: { host: "evil.example" } }, (r) => resolve(r.statusCode)).end();
  });
  server.close();
  assert.equal(foreign, 403);
  assert.deepEqual(calls, []);
});

test("a failed conversion rejects and stores nothing", async () => {
  const { gh, calls } = fakeGh();
  const { server, state, callback } = await start(gh, async () => json(404, {}));
  const failed = assert.rejects(server.done, /HTTP 404[\s\S]*delete it/);
  assert.equal((await callback(`code=c0de&state=${state}`)).status, 500);
  await failed;
  server.close();
  assert.deepEqual(calls, []);
});

test("the JWT is signed with the App's key and issued by its Client ID", () => {
  const [header, payload, signature] = appJwt("Iv1.abc", privateKey, 1000).split(".");
  const verified = createVerify("RSA-SHA256")
    .update(`${header}.${payload}`)
    .verify(publicKey, signature, "base64url");
  assert.ok(verified);
  assert.deepEqual(JSON.parse(Buffer.from(payload, "base64url")), {
    iat: 940,
    exp: 1540,
    iss: "Iv1.abc",
  });
});

const install = (responses) =>
  waitForInstallation({
    fetch: async () => responses.shift(),
    sleep: async () => {},
    owner: "acme",
    repo: "api",
    app: { clientId: "Iv1.abc", privateKey },
    attempts: 3,
  });

test("the installation is awaited and its permissions checked", async () => {
  const granted = { permissions: { administration: "write", metadata: "read" } };
  await install([json(404, {}), json(200, granted)]);
  await assert.rejects(install([json(401, {})]), /HTTP 401/);
  await assert.rejects(
    install([json(200, { permissions: { administration: "read", metadata: "read" } })]),
    /administration: write/,
  );
  await assert.rejects(install([json(404, {}), json(404, {}), json(404, {})]), /not installed/);
});

const environments = (names, policies, custom = true) =>
  fakeGh({
    "repos/acme/api/environments?per_page=100": { environments: names.map((name) => ({ name })) },
    "repos/acme/api/environments/repo-audit": {
      deployment_branch_policy: { custom_branch_policies: custom },
    },
    "repos/acme/api/environments/repo-audit/deployment-branch-policies": {
      branch_policies: policies.map((name) => ({ name })),
    },
  });

const ensure = (gh) =>
  ensureEnvironment(gh, { owner: "acme", repo: "api", defaultBranch: "main", log: () => {} });

test("a missing environment is created for the default branch only", async () => {
  const { gh, calls } = environments([], []);
  await ensure(gh);
  const [, put, post] = calls;
  assert.equal(put.args[2], "PUT");
  assert.deepEqual(JSON.parse(put.input).deployment_branch_policy, {
    protected_branches: false,
    custom_branch_policies: true,
  });
  assert.deepEqual(post.args.slice(-2), ["-f", "name=main"]);
});

test("an existing environment is accepted only when limited to the default branch", async () => {
  await ensure(environments(["repo-audit"], ["main"]).gh);
  await assert.rejects(ensure(environments(["repo-audit"], ["main", "fix/*"]).gh), /main only/);
  await assert.rejects(ensure(environments(["repo-audit"], [], false).gh), /main only/);
});
