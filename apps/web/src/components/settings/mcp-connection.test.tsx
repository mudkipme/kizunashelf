import { beforeEach, expect, it, vi } from "vitest";

import { McpConnection } from "@/components/settings/mcp-connection";
import { render } from "@/test/render";

const state = vi.hoisted(() => ({ launcher: vi.fn(), copy: vi.fn() }));

vi.mock(import("@/lib/desktop"), async (original) => ({
  ...(await original()),
  getMcpLauncher: state.launcher,
  copyText: state.copy,
}));

beforeEach(() => {
  state.launcher.mockReset().mockResolvedValue({ path: "/opt/shelf", temporary: false });
  state.copy.mockReset().mockResolvedValue(undefined);
});

it("copies a read-only setup until changes are allowed", async () => {
  const screen = await render(<McpConnection />);
  const copy = screen.getByRole("button", { name: "Copy: Claude Code command" });
  await copy.click();
  await expect.element(copy).toHaveTextContent("Copied");
  expect(state.copy.mock.lastCall?.[0]).not.toContain("--allow-writes");

  await screen.getByRole("checkbox").click();
  await expect.element(copy).not.toHaveTextContent("Copied");
  await copy.click();
  expect(state.copy.mock.lastCall?.[0]).toContain("mcp --allow-writes");
});

it("offers no setup while macOS runs the app from a temporary location", async () => {
  state.launcher.mockResolvedValue({ path: "/x/AppTranslocation/shelf", temporary: true });
  const screen = await render(<McpConnection />);
  await expect.element(screen.getByText(/Move it to your Applications/)).toBeVisible();
  expect(screen.getByRole("button").elements()).toHaveLength(0);
});
