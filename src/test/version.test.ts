import { describe, expect, it } from "vitest";
import pkg from "../../package.json";
import tauriConf from "../../src-tauri/tauri.conf.json";
import cargoToml from "../../src-tauri/Cargo.toml?raw";

/** The three version declarations must agree, or installers and "About" disagree (Phase 9). */
describe("app version", () => {
  it("package.json, tauri.conf.json and Cargo.toml declare the same version", () => {
    const cargo = /^\[package\][\s\S]*?^version\s*=\s*"([^"]+)"/m.exec(cargoToml)?.[1];
    expect(cargo).toBeDefined();
    expect(tauriConf.version).toBe(pkg.version);
    expect(cargo).toBe(pkg.version);
  });

  it("keeps the macOS 12 universal baseline", () => {
    expect(tauriConf.bundle.macOS.minimumSystemVersion).toBe("12.0");
    expect(tauriConf.bundle.targets).toEqual(expect.arrayContaining(["app", "dmg", "nsis"]));
  });
});
