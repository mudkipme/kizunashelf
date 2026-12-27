import { useEffect, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router-dom";
import { expect, it } from "vitest";

import { useScrollMemory } from "@/hooks/use-scroll-memory";
import { render } from "@/test/render";

type PaneProps = {
  /** Different per test: positions outlive a render, and every memory router
   * calls its first entry `default`. */
  name: string;
  resetOnQuery?: boolean;
};

/** A pane whose content arrives after it mounts, like a page's query result. */
function Pane({ name, resetOnQuery }: PaneProps) {
  const ref = useScrollMemory<HTMLDivElement>(name, { resetOnQuery });
  const [loaded, setLoaded] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setLoaded(true), 50);
    return () => clearTimeout(timer);
  }, []);
  return (
    <div ref={ref} data-testid="pane" style={{ height: 200, overflow: "auto" }}>
      {loaded ? <div style={{ height: 2000 }}>content</div> : null}
    </div>
  );
}

function App(props: PaneProps) {
  const { pathname } = useLocation();
  const navigate = useNavigate();
  return (
    <>
      <Link to="/other">Other</Link>
      <Link to="?page=2">Page 2</Link>
      <Link to="?filter=x" replace>
        Filter
      </Link>
      <button type="button" onClick={() => navigate(-1)}>
        Back
      </button>
      {/* Keyed, so changing page remounts the pane as the app's frame does. */}
      <Pane key={pathname} {...props} />
    </>
  );
}

const pane = () => document.querySelector<HTMLElement>('[data-testid="pane"]')!;

async function scrollTo(top: number) {
  await expect.poll(() => pane().scrollHeight).toBe(2000);
  pane().scrollTop = top;
  // The position is noted by the scroll event, which fires with the next frame.
  await new Promise((resolve) => pane().addEventListener("scroll", resolve, { once: true }));
}

it("returns to where you were, once the content is back", async () => {
  const screen = await render(<App name="back" />);
  await scrollTo(700);

  await screen.getByRole("link", { name: "Other" }).click();
  await expect.poll(() => pane().scrollHeight).toBe(2000);
  expect(pane().scrollTop).toBe(0);

  await screen.getByRole("button", { name: "Back" }).click();
  await expect.poll(() => pane().scrollTop).toBe(700);
});

it("keeps its place when only the query changes", async () => {
  const screen = await render(<App name="query" />);
  await scrollTo(700);
  await screen.getByRole("link", { name: "Filter" }).click();
  await screen.getByRole("link", { name: "Page 2" }).click();
  expect(pane().scrollTop).toBe(700);
});

it("starts each page of results at the top, and restores the previous one", async () => {
  const screen = await render(<App name="results" resetOnQuery />);
  await scrollTo(700);
  await screen.getByRole("link", { name: "Filter" }).click();
  expect(pane().scrollTop).toBe(700);

  await screen.getByRole("link", { name: "Page 2" }).click();
  await expect.poll(() => pane().scrollTop).toBe(0);

  await screen.getByRole("button", { name: "Back" }).click();
  await expect.poll(() => pane().scrollTop).toBe(700);
});
