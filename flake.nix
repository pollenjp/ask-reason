{
  description = "ask-reason: shows why an AI coding agent asks for your approval, before it asks (the Linux and WSL executable)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  };

  outputs =
    { nixpkgs, ... }:
    let
      inherit (nixpkgs) lib;

      # The executable is the Linux and WSL side; Windows uses ask-reason.exe from the release zip
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = lib.genAttrs systems;
      version = (lib.importTOML ./Cargo.toml).workspace.package.version;
    in
    {
      formatter = forAllSystems (system: nixpkgs.legacyPackages.${system}.nixfmt);

      packages = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};

          ask-reason = pkgs.rustPlatform.buildRustPackage {
            pname = "ask-reason";
            inherit version;
            src = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [
                ./Cargo.toml
                ./Cargo.lock
                ./crates/ask-reason-core
                ./crates/ask-reason
                ./examples
                ./skill
              ];
            };
            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [
              "--package"
              "ask-reason"
            ];
            cargoTestFlags = [ "--workspace" ];
            meta = {
              description = "Shows why an AI coding agent asks for your approval, before it asks";
              homepage = "https://github.com/pollenjp/ask-reason";
              license = with lib.licenses; [
                mit
                asl20
              ];
              mainProgram = "ask-reason";
              platforms = lib.platforms.linux;
            };
          };
        in
        {
          default = ask-reason;
          inherit ask-reason;
        }
      );
    };
}
