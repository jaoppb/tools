# cargo-dylint and dylint-link, built from crates.io: nixpkgs does not package them. The version
# must match the `dylint_linting` of packages/design-lints-iced.
{ pkgs }:
let
  version = "6.6.0";
  mk = name: sha: cargoHash: pkgs.rustPlatform.buildRustPackage {
    pname = name; inherit version cargoHash;
    src = pkgs.fetchCrate { pname = name; inherit version; hash = sha; };
    doCheck = false;
    # dylint's build.rs wants its manifest under CARGO_HOME (a crates.io build); the vendor dir is under /build.
    preBuild = "export CARGO_HOME=/build";
    nativeBuildInputs = [ pkgs.pkg-config pkgs.cmake ];
    buildInputs = [ pkgs.openssl pkgs.zlib pkgs.libgit2 ];
  };
in {
  cargo-dylint = mk "cargo-dylint" "sha256-DPOD7c9QzHLv4ghD2dvHlcCoBmcc55wFAqd5pYdakuo=" "sha256-5adREzru1/nDuB2fAhOzTFLmXMbx73gVtq3bs/7JgKE=";
  dylint-link = mk "dylint-link" "sha256-a8l5dMg6JLvJqUgOsmt0VHAOrByqkV9mbE77NLASn8I=" "sha256-+wKDTZrg/ofWUHZD06JAzCagKXs0nxQrNPeUjRJX6g8=";
}
