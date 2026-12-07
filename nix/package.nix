{ lib, rustPlatform }:

rustPlatform.buildRustPackage {
  pname = "lectern";
  version = "0.1.0";

  src = lib.cleanSource ../.;
  cargoLock.lockFile = ../Cargo.lock;
  cargoBuildFlags = [ "-p" "lectern-cli" ];

  # The default check phase runs the Rust suite. Lean and TypeScript are separate
  # toolchains with their own commands (scripts/lint.sh, scripts/build-web.sh); pulling them
  # into the package build would make the binary depend on Node and Lean.
  doCheck = true;

  meta = with lib; {
    description = "Self-hosted public digital library with anonymous reading and admin uploads";
    homepage = "https://github.com/";
    license = licenses.mit;
    mainProgram = "lectern";
    platforms = platforms.linux;
  };
}
