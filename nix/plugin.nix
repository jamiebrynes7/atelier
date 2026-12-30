{ pkgs }:
let
  inherit (pkgs) lib;

  root = ../plugin;
  source = lib.fileset.difference root (lib.fileset.maybeMissing ../plugin/node_modules);
  isTest = file: lib.hasSuffix ".test.ts" file.name || file.name == "testing.ts";
  sourcesIn = lib.fileset.fileFilter (file: (file.hasExt "ts" || file.hasExt "tsx") && !isTest file);
  shipped = lib.fileset.unions [
    ../plugin/package.json
    ../plugin/paseo-plugin.json
    ../plugin/index.client.tsx
    ../plugin/index.server.ts
    (sourcesIn ../plugin/client)
    (sourcesIn ../plugin/server)
    (sourcesIn ../plugin/shared)
  ];
  copyOf = fileset: lib.fileset.toSource { inherit root fileset; };

  plugin = pkgs.runCommandLocal "atelier-paseo-plugin" { } ''
    cp -r ${copyOf shipped} $out
  '';

  npmCheck =
    script: fileset:
    pkgs.buildNpmPackage {
      pname = "atelier-paseo-plugin-${script}";
      version = "0.0.0";
      src = copyOf fileset;
      npmDeps = pkgs.importNpmLock { npmRoot = root; };
      npmConfigHook = pkgs.importNpmLock.npmConfigHook;
      buildPhase = ''
        runHook preBuild
        npm run ${script}
        runHook postBuild
      '';
      installPhase = "touch $out";
    };
in
{
  inherit plugin;

  checks = {
    plugin-build = plugin;
    plugin-typecheck = npmCheck "typecheck" source;
    plugin-typecheck-shipped = npmCheck "typecheck" (
      lib.fileset.unions [
        shipped
        ../plugin/package-lock.json
        ../plugin/tsconfig.json
        ../plugin/tsconfig.client.json
      ]
    );
    plugin-test = npmCheck "test" source;
  };
}
