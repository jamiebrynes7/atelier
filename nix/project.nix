{ pkgs, crane }:
let
  inherit (pkgs) lib;

  buildToolchain = pkgs.rust-bin.stable.latest.default;
  devToolchain = buildToolchain.override {
    extensions = [
      "rust-src"
      "rust-analyzer"
    ];
  };

  craneLib = (crane.mkLib pkgs).overrideToolchain buildToolchain;

  commonArgs = {
    pname = "atelier";
    version = (lib.importTOML ../Cargo.toml).workspace.package.version;
    src = lib.fileset.toSource {
      root = ../.;
      fileset = lib.fileset.unions [
        ../Cargo.toml
        ../Cargo.lock
        ../crates
        ../plugin/contract.json
      ];
    };
    strictDeps = true;
    cargoExtraArgs = "--locked --workspace";
    buildInputs = lib.optionals pkgs.stdenv.hostPlatform.isDarwin [ pkgs.libiconv ];
  };

  atelier = craneLib.buildPackage (
    commonArgs
    // {
      cargoArtifacts = craneLib.buildDepsOnly (commonArgs // { doCheck = false; });
      doCheck = false;
      meta = {
        license = with lib.licenses; [
          mit
          asl20
        ];
        mainProgram = "atelier";
      };
    }
  );

  devProfileArgs = commonArgs // {
    CARGO_PROFILE = "dev";
  };
  checkArgs = devProfileArgs // {
    cargoArtifacts = craneLib.buildDepsOnly devProfileArgs;
    doInstallCargoArtifacts = false;
  };

  plugin = import ./plugin.nix { inherit pkgs; };
in
{
  packages = {
    default = atelier;
    inherit (plugin) plugin;
  };

  checks = {
    build = atelier;
    rust-fmt = craneLib.cargoFmt { inherit (commonArgs) src pname version; };
    rust-clippy = craneLib.cargoClippy (
      checkArgs // { cargoClippyExtraArgs = "--all-targets -- -D warnings"; }
    );
    rust-test = craneLib.cargoNextest (checkArgs // { nativeBuildInputs = [ pkgs.git ]; });
    nixfmt = pkgs.runCommandLocal "nixfmt-check" { nativeBuildInputs = [ pkgs.nixfmt ]; } ''
      find ${../flake.nix} ${./.} -name "*.nix" -exec nixfmt --check {} +
      touch $out
    '';
    ast-grep = import ./checks/ast-grep.nix { inherit pkgs; };
  }
  // plugin.checks;

  devShells.default = pkgs.mkShell {
    packages = [
      devToolchain
      pkgs.ast-grep
      pkgs.cargo-nextest
      pkgs.nil
      pkgs.nixfmt
      pkgs.nodejs
    ];
    RUST_SRC_PATH = "${devToolchain}/lib/rustlib/src/rust/library";
  };
}
