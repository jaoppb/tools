{
  description = "Issue workflow and repository automation tools";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    # The devShell runs on the nightly this input locks (flake.lock): `cargo dylint` needs the
    # compiler's internals. `packages.tools` and the CI action keep the stable nixpkgs rustc.
    fenix = {
      url = "github:nix-community/fenix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, flake-utils, fenix }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
        # One pinned nightly for the whole devShell, the one `dylint_linting` is released against (see
        # packages/design-lints-iced): dylint links lints against the compiler's own crates, so it
        # needs `rustc-dev` and `llvm-tools`. Bump the date with the dylint version.
        nightly = (fenix.packages.${system}.toolchainOf {
          channel = "nightly";
          date = "2026-10-01";
          sha256 = "sha256-3WdpxwqrNvUtIfg04W5JkdKv4VbHBdikX3Jb7YGBRGw=";
        }).withComponents [
          "cargo" "clippy" "rust-src" "rustc" "rustfmt" "rustc-dev" "llvm-tools-preview"
        ];
        dylint = import ./nix/dylint.nix { inherit pkgs; };
        cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
        tools = pkgs.rustPlatform.buildRustPackage {
          pname = "tools";
          version = cargoToml.workspace.package.version;
          src = ./.;
          cargoLock = {
            lockFile = ./Cargo.lock;
          };
          buildAndTestSubdir = "crates/cli";
          # The changelog test builds a repository with git, and the binary it runs calls git diff.
          nativeCheckInputs = [ pkgs.git ];
          # `tools changelog check` runs `git diff`: put git on the installed binary's PATH, ahead of
          # the caller's own, so the package works where git is not installed (minimal containers).
          nativeBuildInputs = [ pkgs.makeWrapper ];
          postFixup = ''
            wrapProgram $out/bin/tools --prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.git ]}
          '';
        };
      in rec {
        packages.tools = tools;
        packages.default = tools;
        # `nix flake check` only evaluates packages; as a check it builds and tests in the sandbox.
        checks.tools = tools;
        # Runs the packaged binary with a PATH that has no git: it fails on an unwrapped binary
        # ("failed to run git"), so the runtime `git` of the package stays covered.
        checks.tools-runtime-git = pkgs.runCommand "tools-runtime-git" {} ''
          export HOME=$TMPDIR GIT_CONFIG_NOSYSTEM=1
          git=${pkgs.git}/bin/git
          mkdir repo && cd repo
          $git init --quiet --initial-branch=main
          $git config user.email ci@example.com
          $git config user.name ci
          $git commit --quiet --allow-empty -m base
          $git checkout --quiet -b change
          mkdir crates && echo x > crates/lib.rs
          $git add . && $git commit --quiet -m code
          # PATH holds coreutils only, so any git the binary finds is the one the wrapper adds.
          export PATH=${pkgs.coreutils}/bin
          status=0
          ${tools}/bin/tools changelog check --base main --skip-label skip \
            --watch crates/ --changelog CHANGELOG.md 2> err || status=$?
          cat err
          # Exit 1 is the verdict ("touches crates/ without CHANGELOG.md"); 2 means git is missing.
          [ "$status" -eq 1 ] || { echo "expected exit 1, got $status" >&2; exit 1; }
          touch $out
        '';

        devShells.default = pkgs.mkShell ({
          packages = with pkgs; [
            # dylint finds the compiler through rustup: shellHook links the nightly in as
            # `nix-nightly-<target>` (dylint parses a target out of the name), and the rustup proxies (cargo, rustc) come first so that every cargo
            # sets RUSTUP_TOOLCHAIN for its children, as dylint's driver build requires.
            rustup
            nightly
            dylint.cargo-dylint
            dylint.dylint-link
            gh
            jq
            just
            lefthook
            # `just workflows-check`: workflow lint (actionlint runs shellcheck on `run:` blocks)
            # and the release scripts with their harnesses.
            actionlint
            shellcheck
            git
            sccache
            # `just design-web-test`: the ESLint and Stylelint plugins of `packages/design-lints-web`.
            nodejs
            # `just design-compose-test`: the detekt rule set of `packages/design-lints-compose`.
            jdk17
            gradle_9
          ] ++ pkgs.lib.optional pkgs.stdenv.hostPlatform.isLinux pkgs.mold;
          # Checked by the justfile's `_devshell` guard: recipes run only with this toolchain.
          TOOLS_DEVSHELL = "1";
          JAVA_HOME = "${pkgs.jdk17.home}";
          RUSTUP_TOOLCHAIN = "nix-nightly-${pkgs.stdenv.hostPlatform.rust.rustcTarget}";
          shellHook = ''
            export RUSTUP_HOME="''${XDG_CACHE_HOME:-$HOME/.cache}/tools-devshell/rustup"
            mkdir -p "$RUSTUP_HOME"
            RUSTUP_TOOLCHAIN= rustup toolchain link "nix-nightly-${pkgs.stdenv.hostPlatform.rust.rustcTarget}" ${nightly} >/dev/null 2>&1 || true
          '';
          # Compiled crates are shared across worktrees and `just check-features` builds. Only the
          # devShell has it: `packages.tools` and the checks build in the sandbox without it. Opt
          # out with `RUSTC_WRAPPER=` (see CONTRIBUTING.md "Build cache (sccache)").
          RUSTC_WRAPPER = "sccache";
        } // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          # Link test and tool binaries with mold through the gcc driver of the devShell. It is
          # set here, not in a committed .cargo/config.toml: that file would also reach
          # `action.yml` build-from-source (a plain rustup runner without mold) and the sandbox
          # builds of `packages.tools`. The variable name is the target triple, upper-cased.
          "CARGO_TARGET_${pkgs.lib.toUpper (builtins.replaceStrings [ "-" ] [ "_" ] pkgs.stdenv.hostPlatform.rust.rustcTarget)}_RUSTFLAGS" = "-C link-arg=-fuse-ld=mold";
        });
      }
    );
}
