import { expect, it } from "vitest";

import { mcpClaudeCommand, mcpClientConfig } from "@/lib/mcp-config";

it("asks for write access only when it is allowed", () => {
  const args = (allowWrites: boolean) =>
    JSON.parse(mcpClientConfig("/opt/shelf", allowWrites)).mcpServers.kizunashelf.args;
  expect(args(false)).toEqual(["mcp"]);
  expect(args(true)).toEqual(["mcp", "--allow-writes"]);
  expect(mcpClaudeCommand("/opt/shelf", false)).not.toContain("--allow-writes");
});

it("quotes the path for the platform's shell", () => {
  expect(mcpClaudeCommand("/Users/a b/it's $HOME/shelf", true)).toBe(
    String.raw`claude mcp add --scope user kizunashelf -- '/Users/a b/it'\''s $HOME/shelf' mcp --allow-writes`,
  );
  const windows = String.raw`C:\Users\A B\AppData\Local\KizunaShelf\kizunashelf-desktop.exe`;
  expect(mcpClaudeCommand(windows, false)).toBe(
    `claude mcp add --scope user kizunashelf -- "${windows}" mcp`,
  );
  expect(JSON.parse(mcpClientConfig(windows, false)).mcpServers.kizunashelf.command).toBe(windows);
});
