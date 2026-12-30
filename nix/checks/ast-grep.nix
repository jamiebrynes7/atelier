{ pkgs }:
let
  inherit (pkgs) lib;

  isLinted =
    file:
    lib.any file.hasExt [
      "rs"
      "ts"
      "tsx"
      "nix"
      "yml"
      "yaml"
    ];

  src = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.unions [
      ../../sgconfig.yml
      ../../ast-grep
      (lib.fileset.fileFilter isLinted ../..)
    ];
  };
in
pkgs.runCommandLocal "ast-grep-check" { nativeBuildInputs = [ pkgs.ast-grep ]; } ''
  cd ${src}
  ast-grep test --skip-snapshot-tests
  ast-grep scan --no-ignore hidden
  touch $out
''
