import { Trans, useLingui } from "@lingui/react/macro";
import { useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import { copyText, getMcpLauncher, type McpLauncher } from "@/lib/desktop";
import { mcpClaudeCommand, mcpClientConfig } from "@/lib/mcp-config";

import { SettingsSection } from "./settings-controls";

/**
 * Desktop-only: how an MCP client on this machine launches this copy of the app
 * as a server over stdin/stdout. The self-hosted web server has an HTTP endpoint
 * instead, configured by its operator, so this is not shown there.
 */
export function McpConnection() {
  const { t } = useLingui();
  const [launcher, setLauncher] = useState<McpLauncher>();
  const [allowWrites, setAllowWrites] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    getMcpLauncher()
      .then(setLauncher)
      .catch((reason) => setError(String(reason)));
  }, []);

  return (
    <SettingsSection
      title={t`Connect an AI assistant`}
      description={t`Let an assistant on this computer, such as Claude, use your library through MCP. What it reads is sent to the AI service behind it.`}
    >
      {error ? <p className="text-xs text-destructive">{error}</p> : null}
      {launcher?.temporary ? (
        <p className="text-sm">
          <Trans>
            macOS is running KizunaShelf from a temporary location. Move it to your Applications
            folder and open it again to connect an assistant.
          </Trans>
        </p>
      ) : null}
      {launcher && !launcher.temporary ? (
        <>
          <label className="flex items-start gap-2 text-sm">
            <input
              type="checkbox"
              className="mt-0.5"
              checked={allowWrites}
              onChange={(event) => setAllowWrites(event.target.checked)}
            />
            <span>
              <Trans>Allow changes</Trans>
              <span className="block text-xs text-muted-foreground">
                <Trans>
                  Includes creating, editing, and deleting entities. Copy the setup again after
                  changing this.
                </Trans>
              </span>
            </span>
          </label>
          <Snippet
            label={t`Claude Code command`}
            text={mcpClaudeCommand(launcher.path, allowWrites)}
          />
          <Snippet
            label={t`Configuration for Claude Desktop and other clients`}
            text={mcpClientConfig(launcher.path, allowWrites)}
          />
          <p className="text-xs text-muted-foreground">
            <Trans>
              The assistant uses the vault that is open here when it connects. If you move the app
              or its file name changes, copy the setup again.
            </Trans>
          </p>
        </>
      ) : null}
    </SettingsSection>
  );
}

function Snippet({ label, text }: { label: string; text: string }) {
  const { t } = useLingui();
  const [copied, setCopied] = useState<string>();
  const [error, setError] = useState<string>();

  async function copy() {
    setError(undefined);
    try {
      await copyText(text);
      setCopied(text);
    } catch (reason) {
      setError(String(reason));
    }
  }

  return (
    <div className="flex min-w-0 flex-col gap-1">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-muted-foreground">{label}</span>
        <Button
          type="button"
          variant="outline"
          size="sm"
          aria-label={t`Copy: ${label}`}
          onClick={copy}
        >
          {/* Compared by content, so a changed snippet asks to be copied again. */}
          {copied === text ? <Trans>Copied</Trans> : <Trans>Copy</Trans>}
        </Button>
      </div>
      <pre className="overflow-x-auto rounded-md border bg-muted p-2 font-mono text-xs select-text">
        {text}
      </pre>
      {error ? <span className="text-xs text-destructive">{error}</span> : null}
    </div>
  );
}
