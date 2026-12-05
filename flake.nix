{
  description = "nrc-lua -《洛克王国：世界》Lua 字节码工具";

  inputs = {
    nixpkgs.url = "https://channels.nixos.org/nixos-unstable/nixexprs.tar.zst";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { self, nixpkgs, rust-overlay }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAll = function: nixpkgs.lib.genAttrs systems (system: function (pkgsFor system));
      pkgsFor =
        system:
        import nixpkgs {
          inherit system;
          overlays = [ (import rust-overlay) ];
        };
      rustToolchain =
        pkgs:
        pkgs.rust-bin.stable.latest.default.override {
          extensions = [
            "rust-src"
            "rustfmt"
            "clippy"
          ];
        };
      rustPlatformFor =
        pkgs:
        pkgs.makeRustPlatform {
          cargo = rustToolchain pkgs;
          rustc = rustToolchain pkgs;
        };
      source = nixpkgs.lib.fileset.toSource {
        root = ./.;
        fileset = nixpkgs.lib.fileset.unions [
          ./Cargo.toml
          ./Cargo.lock
          ./src
        ];
      };
    in
    {
      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = [
            (rustToolchain pkgs)
            pkgs.lua5_4
          ];
          RUST_SRC_PATH = "${rustToolchain pkgs}/lib/rustlib/src/rust/library";
        };
      });

      packages = forAll (pkgs: {
        default = (rustPlatformFor pkgs).buildRustPackage {
          pname = "nrc-lua";
          version = "0.1.0";
          src = source;
          cargoLock.lockFile = ./Cargo.lock;
          meta = {
            description = "《洛克王国：世界》Lua 字节码工具";
            license = pkgs.lib.licenses.gpl3Only;
            mainProgram = "nrc-lua";
            platforms = pkgs.lib.platforms.linux;
          };
        };
      });

      apps = nixpkgs.lib.genAttrs systems (system: {
        default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/nrc-lua";
          meta.description = "《洛克王国：世界》Lua 字节码工具";
        };
      });
    };
}
