{
  description = "Lectern — self-hosted public digital library";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f:
        nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: rec {
        lectern = pkgs.callPackage ./nix/package.nix { };
        default = lectern;
      });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            clippy
            rustc
            rustfmt
            sqlite
            curl
            nodejs
            typescript
            lean4
          ];
          shellHook = ''
            echo "Lectern dev shell: cargo test; bash scripts/lint.sh; (cd formal && lake build)"
          '';
        };
      });

      overlays.default = final: _prev: {
        lectern = final.callPackage ./nix/package.nix { };
      };

      nixosModules = {
        lectern = ./nix/module.nix;
        default = ./nix/module.nix;
      };
    };
}
