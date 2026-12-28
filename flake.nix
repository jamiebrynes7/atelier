{
  description = "Atelier — orchestrates coding agents across many repositories";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-26.11";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
  };

  outputs =
    {
      nixpkgs,
      rust-overlay,
      crane,
      ...
    }:
    let
      inherit (nixpkgs) lib;

      systems = [
        "aarch64-darwin"
        "x86_64-linux"
      ];

      projectFor =
        system:
        import ./nix/project.nix {
          inherit crane;
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
          };
        };

      perSystem = output: lib.genAttrs systems (system: (projectFor system).${output});
    in
    {
      packages = perSystem "packages";
      checks = perSystem "checks";
      devShells = perSystem "devShells";
    };
}
