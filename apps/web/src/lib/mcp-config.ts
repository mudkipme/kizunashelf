/** The name the server gets in an MCP client's configuration. */
const SERVER_NAME = "kizunashelf";

function launchArgs(allowWrites: boolean) {
  return allowWrites ? ["mcp", "--allow-writes"] : ["mcp"];
}

/** The `mcpServers` JSON that Claude Desktop and most other clients read. */
export function mcpClientConfig(path: string, allowWrites: boolean) {
  const server = { command: path, args: launchArgs(allowWrites) };
  return JSON.stringify({ mcpServers: { [SERVER_NAME]: server } }, null, 2);
}

/** The terminal command that adds the server to Claude Code for every project. */
export function mcpClaudeCommand(path: string, allowWrites: boolean) {
  return [
    `claude mcp add --scope user ${SERVER_NAME} --`,
    quoteForShell(path),
    ...launchArgs(allowWrites),
  ].join(" ");
}

function quoteForShell(path: string) {
  // A Windows path cannot contain a double quote; POSIX shells expand `$` and
  // backticks inside double quotes, so those get single quotes.
  if (/^([a-z]:|\\)\\/i.test(path)) return `"${path}"`;
  return `'${path.replaceAll("'", `'\\''`)}'`;
}
