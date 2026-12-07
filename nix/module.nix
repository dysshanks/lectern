{ config, lib, pkgs, ... }:

let
  cfg = config.services.lectern;
  state = cfg.stateDir;
  staticDir = if cfg.staticDir != null then cfg.staticDir else "${state}/web";
  commonEnvironment = {
    RUST_LOG = "info";
    LECTERN_DB = "${state}/db/lectern.sqlite";
    LECTERN_STORAGE_ROOT = state;
    LECTERN_MAX_UPLOAD_BYTES = toString cfg.maxUploadBytes;
  };
in
{
  options.services.lectern = {
    enable = lib.mkEnableOption "the Lectern digital library";

    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { }";
      description = "The lectern package to run.";
    };

    user = lib.mkOption { type = lib.types.str; default = "lectern"; };
    group = lib.mkOption { type = lib.types.str; default = "lectern"; };

    stateDir = lib.mkOption {
      type = lib.types.path;
      default = "/var/lib/lectern";
      description = "Database, published content and staging live below this directory.";
    };

    bind = lib.mkOption { type = lib.types.str; default = "127.0.0.1"; };
    port = lib.mkOption { type = lib.types.port; default = 8080; };

    staticDir = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = ''
        Compiled frontend assets. Defaults to ''${stateDir}/web; copy web/ there after
        running scripts/build-web.sh. Ensure files are world-readable.
      '';
    };

    environmentFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = ''
        systemd EnvironmentFile with LECTERN_ADMIN_PASSWORD or LECTERN_ADMIN_TOKEN.
        Create it with mode 0600 outside the Nix store, for example
        /run/keys/lectern.env. Without it the admin API is disabled (503).
      '';
    };

    maxUploadBytes = lib.mkOption { type = lib.types.int; default = 209715200; };

    openFirewall = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Open the listener port. Prefer a reverse proxy or Tailscale Funnel.";
    };
  };

  config = lib.mkIf cfg.enable {
    users.groups.${cfg.group} = { };

    users.users.${cfg.user} = {
      isSystemUser = true;
      group = cfg.group;
      home = state;
      createHome = false;
      description = "Lectern service account";
    };

    systemd.tmpfiles.rules = map
      (dir: "d ${state}/${dir} 0750 ${cfg.user} ${cfg.group} -")
      [ "db" "staging" "quarantine" "published" "covers" "thumbnails" "temporary" "manifests" "web" ];

    systemd.services.lectern-server = {
      description = "Lectern catalogue server";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];

      environment = commonEnvironment // {
        LECTERN_BIND = "${cfg.bind}:${toString cfg.port}";
        LECTERN_STATIC_DIR = staticDir;
      };

      serviceConfig = {
        ExecStart = "${cfg.package}/bin/lectern server";
        User = cfg.user;
        Group = cfg.group;
        WorkingDirectory = state;
        Restart = "on-failure";
        RestartSec = 2;
        KillSignal = "SIGTERM";
        TimeoutStopSec = 30;
        EnvironmentFile = lib.optional (cfg.environmentFile != null) cfg.environmentFile;

        NoNewPrivileges = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        ProtectClock = true;
        ProtectHostname = true;
        RestrictAddressFamilies = [ "AF_INET" "AF_INET6" "AF_UNIX" ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        SystemCallArchitectures = "native";
        ReadWritePaths = [ "${state}/db" "${state}/temporary" ];
        MemoryMax = "512M";
        TasksMax = 256;
        LimitNOFILE = 4096;
      };
    };

    systemd.services.lectern-worker = {
      description = "Lectern upload validation worker";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" "lectern-server.service" ];
      wants = [ "network-online.target" ];

      environment = commonEnvironment;

      serviceConfig = {
        ExecStart = "${cfg.package}/bin/lectern worker";
        User = cfg.user;
        Group = cfg.group;
        WorkingDirectory = state;
        Restart = "on-failure";
        RestartSec = 5;
        TimeoutStopSec = 60;
        EnvironmentFile = lib.optional (cfg.environmentFile != null) cfg.environmentFile;

        NoNewPrivileges = true;
        PrivateTmp = true;
        PrivateDevices = true;
        PrivateNetwork = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        ProtectClock = true;
        ProtectHostname = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        SystemCallArchitectures = "native";
        ReadWritePaths = [ "${state}/staging" "${state}/quarantine" "${state}/published" "${state}/temporary" "${state}/db" ];
        MemoryMax = "1G";
        TasksMax = 64;
        LimitNOFILE = 1024;
      };
    };

    networking.firewall.allowedTCPPorts = lib.optional cfg.openFirewall cfg.port;
  };
}
