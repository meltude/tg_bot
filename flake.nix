{
  description = "olxbuds - Telegram bot that accepts channel post suggestions and publishes approved ones";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f system (import nixpkgs { inherit system; }));

      olxbudsPackage = pkgs:
        let
          cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
        in
        pkgs.rustPlatform.buildRustPackage {
          pname = cargoToml.package.name;
          version = cargoToml.package.version;

          # Only ship the files needed for the build. Do NOT use `self` or `./.`:
          # this directory may contain `.env` (bot token) and `target/`.
          src = pkgs.lib.fileset.toSource {
            root = ./.;
            fileset = pkgs.lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./src
            ];
          };

          cargoLock.lockFile = ./Cargo.lock;

          meta = {
            description = "Telegram bot that accepts channel post suggestions and publishes approved ones";
            mainProgram = "olxbuds";
            platforms = pkgs.lib.platforms.unix;
          };
        };
    in
    {
      packages = forAllSystems (system: pkgs: {
        default = olxbudsPackage pkgs;
        olxbuds = olxbudsPackage pkgs;
      });

      apps = forAllSystems (system: _pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/olxbuds";
        };
      });

      devShells = forAllSystems (system: pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc rustfmt clippy ];
        };
      });

      checks = forAllSystems (system: _pkgs: {
        olxbuds = self.packages.${system}.default;
      });

      overlays.default = final: _prev: {
        olxbuds = self.packages.${final.stdenv.hostPlatform.system}.default;
      };

      nixosModules.default = { config, lib, pkgs, ... }:
        let
          cfg = config.services.olxbuds;
        in
        {
          options.services.olxbuds = {
            enable = lib.mkEnableOption "the olxbuds Telegram bot";

            package = lib.mkOption {
              type = lib.types.package;
              default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
              defaultText = lib.literalExpression "olxbuds.packages.${pkgs.stdenv.hostPlatform.system}.default";
              description = "The olxbuds package to use.";
            };

            environmentFile = lib.mkOption {
              type = lib.types.str;
              example = "/etc/olxbuds.env";
              description = ''
                Absolute path on the host to a KEY=VALUE file containing BOT_TOKEN,
                CHANNEL_ID and (optionally) ADMIN_IDS. Keep it outside the Nix store,
                for example /etc/olxbuds.env with mode 0600, so the bot token is not
                copied into the world-readable Nix store.
              '';
            };

            extraEnvironment = lib.mkOption {
              type = lib.types.attrsOf lib.types.str;
              default = { };
              example = { RUST_LOG = "debug"; };
              description = "Extra environment variables for the bot service.";
            };

            user = lib.mkOption {
              type = lib.types.str;
              default = "olxbuds";
              description = "System user the bot runs as. When left at the default, the user is created automatically.";
            };

            group = lib.mkOption {
              type = lib.types.str;
              default = "olxbuds";
              description = "System group the bot runs as. When left at the default, the group is created automatically.";
            };
          };

          config = lib.mkIf cfg.enable {
            assertions = [
              {
                assertion = builtins.substring 0 1 cfg.environmentFile == "/";
                message = "services.olxbuds.environmentFile must be an absolute path on the host (e.g. /etc/olxbuds.env), not a Nix store path.";
              }
            ];

            users.users = lib.mkIf (cfg.user == "olxbuds") {
              olxbuds = {
                isSystemUser = true;
                group = cfg.group;
                home = "/var/lib/olxbuds";
              };
            };

            users.groups = lib.mkIf (cfg.group == "olxbuds") {
              olxbuds = { };
            };

            systemd.services.olxbuds = {
              description = "olxbuds Telegram bot";
              wantedBy = [ "multi-user.target" ];
              after = [ "network-online.target" ];
              wants = [ "network-online.target" ];

              environment = {
                DATA_FILE = "/var/lib/olxbuds/submissions.json";
                RUST_LOG = "info";
              } // cfg.extraEnvironment;

              serviceConfig = {
                ExecStart = lib.getExe cfg.package;
                EnvironmentFile = cfg.environmentFile;
                User = cfg.user;
                Group = cfg.group;
                WorkingDirectory = "/var/lib/olxbuds";
                Restart = "on-failure";
                RestartSec = 5;

                # Creates /var/lib/olxbuds owned by User/Group and keeps it
                # writable even with ProtectSystem=strict.
                StateDirectory = "olxbuds";
                StateDirectoryMode = "0700";
                UMask = "0077";

                NoNewPrivileges = true;
                PrivateTmp = true;
                PrivateDevices = true;
                ProtectSystem = "strict";
                ProtectHome = true;
                ProtectKernelTunables = true;
                ProtectKernelModules = true;
                ProtectControlGroups = true;
                RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
                RestrictNamespaces = true;
                RestrictRealtime = true;
                RestrictSUIDSGID = true;
                LockPersonality = true;
                MemoryDenyWriteExecute = true;
                SystemCallArchitectures = "native";
                CapabilityBoundingSet = "";
                AmbientCapabilities = "";
              };
            };
          };
        };

      nixosModules.olxbuds = self.nixosModules.default;
    };
}
