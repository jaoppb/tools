#!/usr/bin/env node
// Creates the GitHub App of the shared repository audit (`audit-repo.yml`) from a manifest and
// wires it up: a local page posts the manifest to GitHub, the returned Client ID and private key go
// straight into the `repo-audit` environment, and the installation is verified with that key.
// The private key stays in memory and on `gh`'s stdin: never printed, never written to disk.
//
// Usage: node scripts/create-audit-app.mjs OWNER/REPO

import { execFile } from "node:child_process";
import { createSign, randomBytes } from "node:crypto";
import { createServer } from "node:http";
import { pathToFileURL } from "node:url";

export const ENVIRONMENT = "repo-audit";
export const PERMISSIONS = { administration: "write", metadata: "read" };
const API = "https://api.github.com";

const escapeHtml = (text) =>
  String(text).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** Runs `gh`, writing `input` to its stdin. */
export function runGh(args, input) {
  return new Promise((resolve, reject) => {
    const child = execFile("gh", args, (error, stdout, stderr) => {
      if (error) reject(new Error(`gh ${args.join(" ")}: ${stderr.trim() || error.message}`));
      else resolve(stdout);
    });
    child.stdin.end(input ?? "");
  });
}

export function parseRepository(argument) {
  const match = /^([A-Za-z0-9-]+)\/([A-Za-z0-9._-]+)$/.exec(argument ?? "");
  if (!match) throw new Error("usage: create-audit-app.mjs OWNER/REPO");
  return { owner: match[1], repo: match[2] };
}

export function appName(repo) {
  const name = `${repo}-repo-audit`;
  if (name.length > 34) {
    throw new Error(`GitHub App names are limited to 34 characters: ${name}`);
  }
  return name;
}

export function buildManifest({ owner, repo, redirectUrl }) {
  return {
    name: appName(repo),
    url: `https://github.com/${owner}/${repo}`,
    description: `Repository audit of ${owner}/${repo} (audit-repo.yml)`,
    redirect_url: redirectUrl,
    public: false,
    default_permissions: PERMISSIONS,
    default_events: [],
  };
}

/** The JWT a GitHub App authenticates with; the Client ID is a valid issuer. */
export function appJwt(clientId, privateKey, now = Math.floor(Date.now() / 1000)) {
  const encode = (value) => Buffer.from(JSON.stringify(value)).toString("base64url");
  const body = `${encode({ alg: "RS256", typ: "JWT" })}.${encode({ iat: now - 60, exp: now + 540, iss: clientId })}`;
  return `${body}.${createSign("RSA-SHA256").update(body).sign(privateKey, "base64url")}`;
}

/**
 * Makes sure `repo-audit` exists and deploys from the default branch only, so that no other
 * branch or pull request can read the key. An environment with other rules is refused, not edited.
 */
export async function ensureEnvironment(gh, { owner, repo, defaultBranch, log }) {
  const base = `repos/${owner}/${repo}/environments`;
  const names = JSON.parse(await gh(["api", `${base}?per_page=100`])).environments.map((e) => e.name);
  const policies = `${base}/${ENVIRONMENT}/deployment-branch-policies`;
  if (!names.includes(ENVIRONMENT)) {
    await gh(
      ["api", "--method", "PUT", `${base}/${ENVIRONMENT}`, "--input", "-"],
      JSON.stringify({
        deployment_branch_policy: { protected_branches: false, custom_branch_policies: true },
      }),
    );
    await gh(["api", "--method", "POST", policies, "-f", `name=${defaultBranch}`]);
    log(`Created the ${ENVIRONMENT} environment, limited to ${defaultBranch}.`);
    return;
  }
  const environment = JSON.parse(await gh(["api", `${base}/${ENVIRONMENT}`]));
  const allowed = environment.deployment_branch_policy?.custom_branch_policies
    ? JSON.parse(await gh(["api", policies])).branch_policies.map((p) => p.name)
    : [];
  if (allowed.length !== 1 || allowed[0] !== defaultBranch) {
    throw new Error(
      `the ${ENVIRONMENT} environment must deploy from ${defaultBranch} only; ` +
        `fix it in Settings → Environments of ${owner}/${repo} and run this again`,
    );
  }
}

export async function storeSecrets(gh, { owner, repo }, { clientId, privateKey }) {
  const target = ["--repo", `${owner}/${repo}`, "--env", ENVIRONMENT];
  await gh(["secret", "set", "AUDIT_APP_CLIENT_ID", ...target], clientId);
  await gh(["secret", "set", "AUDIT_APP_PRIVATE_KEY", ...target], privateKey);
}

/** Polls until the App is installed on the repository, authenticating with the new key. */
export async function waitForInstallation({ fetch, sleep, owner, repo, app, attempts }) {
  for (let attempt = 0; attempt < attempts; attempt += 1) {
    const response = await fetch(`${API}/repos/${owner}/${repo}/installation`, {
      headers: {
        accept: "application/vnd.github+json",
        authorization: `Bearer ${appJwt(app.clientId, app.privateKey)}`,
      },
    });
    if (response.ok) {
      const { permissions } = await response.json();
      for (const [name, level] of Object.entries(PERMISSIONS)) {
        if (permissions?.[name] !== level) {
          throw new Error(`the installation lacks the ${name}: ${level} permission`);
        }
      }
      return;
    }
    // 404: not installed yet. Anything else (401: bad key) will not fix itself.
    if (response.status !== 404) {
      throw new Error(`GitHub rejected the App's credentials (HTTP ${response.status})`);
    }
    await sleep();
  }
  throw new Error(`the App was not installed on ${owner}/${repo} in time`);
}

const page = (title, body) =>
  `<!doctype html><meta charset="utf-8"><title>${escapeHtml(title)}</title>` +
  `<body style="font-family:sans-serif;max-width:40rem;margin:3rem auto;line-height:1.5">` +
  `<h1>${escapeHtml(title)}</h1>${body}`;

/**
 * Serves the page on 127.0.0.1 until GitHub redirects back with the manifest code.
 * `done` resolves with the created App once its secrets are stored.
 */
export async function serveManifest({ owner, repo, organization, gh, fetch }) {
  const state = randomBytes(16).toString("hex");
  let settle;
  const done = new Promise((resolve, reject) => {
    settle = { resolve, reject };
  });
  let used = false;
  let origin;

  const server = createServer(async (request, response) => {
    const send = (status, html) => {
      response.writeHead(status, { "content-type": "text/html; charset=utf-8", connection: "close" });
      response.end(html);
    };
    const url = new URL(request.url, origin);
    // A foreign Host header means another site resolved its own name to this server.
    if (request.headers.host !== new URL(origin).host) return send(403, page("Forbidden", ""));

    if (url.pathname === "/") {
      const manifest = buildManifest({ owner, repo, redirectUrl: `${origin}/callback` });
      const settings = organization
        ? `https://github.com/organizations/${owner}/settings/apps/new`
        : "https://github.com/settings/apps/new";
      return send(
        200,
        page(
          `Create ${manifest.name}`,
          `<p>Private App for <b>${escapeHtml(`${owner}/${repo}`)}</b>: Administration (read and write), Metadata (read), no webhook.</p>` +
            `<p>If an older App already holds this name, delete it first.</p>` +
            `<form method="post" action="${settings}?state=${state}">` +
            `<input type="hidden" name="manifest" value="${escapeHtml(JSON.stringify(manifest))}">` +
            `<button style="font-size:1.1rem;padding:.5rem 1rem">Create the App on GitHub</button></form>`,
        ),
      );
    }

    if (url.pathname !== "/callback") return send(404, page("Not found", ""));
    const code = url.searchParams.get("code");
    if (used || url.searchParams.get("state") !== state || !/^[A-Za-z0-9_-]+$/.test(code ?? "")) {
      return send(400, page("Invalid callback", ""));
    }
    used = true;
    try {
      const conversion = await fetch(`${API}/app-manifests/${code}/conversions`, {
        method: "POST",
        headers: { accept: "application/vnd.github+json" },
      });
      if (!conversion.ok) throw new Error(`manifest conversion failed (HTTP ${conversion.status})`);
      const { slug, client_id: clientId, pem: privateKey } = await conversion.json();
      await storeSecrets(gh, { owner, repo }, { clientId, privateKey });
      const install = `https://github.com/apps/${encodeURIComponent(slug)}/installations/new`;
      send(
        200,
        page(
          "Secrets stored",
          `<p>Now <a href="${install}">install ${escapeHtml(slug)}</a>: choose <b>Only select repositories</b> → ${escapeHtml(repo)}.</p>`,
        ),
      );
      settle.resolve({ slug, clientId, privateKey, install });
    } catch (error) {
      send(500, page("Failed", `<p>${escapeHtml(error.message)}</p>`));
      settle.reject(
        new Error(`${error.message}\nIf GitHub created the App, delete it before running this again.`),
      );
    }
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  origin = `http://127.0.0.1:${server.address().port}`;
  return { url: `${origin}/`, done, close: () => server.close() };
}

async function main(argument) {
  const { owner, repo } = parseRepository(argument);
  appName(repo);
  const log = (line) => console.log(line);
  const repository = JSON.parse(await runGh(["api", `repos/${owner}/${repo}`]));
  await ensureEnvironment(runGh, { owner, repo, defaultBranch: repository.default_branch, log });

  const server = await serveManifest({
    owner,
    repo,
    organization: repository.owner.type === "Organization",
    gh: runGh,
    fetch,
  });
  const timeout = setTimeout(() => {
    console.error("error: timed out waiting for GitHub");
    process.exit(1);
  }, 15 * 60_000);
  log(`Open ${server.url}`);
  if (process.platform === "linux") execFile("xdg-open", [server.url], () => {});

  const app = await server.done;
  clearTimeout(timeout);
  server.close();
  log(`Stored AUDIT_APP_CLIENT_ID and AUDIT_APP_PRIVATE_KEY in ${ENVIRONMENT}.`);
  log(`Install the App: ${app.install}`);
  await waitForInstallation({
    fetch,
    sleep: () => new Promise((resolve) => setTimeout(resolve, 5000)),
    owner,
    repo,
    app,
    attempts: 180,
  });
  log(`Done: ${app.slug} is installed on ${owner}/${repo} with the expected permissions.`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv[2]).catch((error) => {
    console.error(`error: ${error.message}`);
    process.exit(1);
  });
}
