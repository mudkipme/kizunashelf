import { useState } from "react";
import { expect, it, vi } from "vitest";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogContent,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { render } from "@/test/render";

function MenuWithDialog() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger>Menu</DropdownMenuTrigger>
        <DropdownMenuContent>
          <DropdownMenuItem onSelect={() => setOpen(true)}>Rename</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent aria-describedby={undefined}>
          <DialogTitle>Rename</DialogTitle>
        </DialogContent>
      </Dialog>
    </>
  );
}

// The utilities come from a plugin; without it these classes are silently inert.
it("animates menus and dialogs, and leaves the page usable after both", async () => {
  const screen = await render(<MenuWithDialog />);
  const trigger = screen.getByRole("button", { name: "Menu" });
  await trigger.click();
  const menu = screen.getByRole("menu");
  await expect.element(menu).toBeVisible();
  expect(getComputedStyle(menu.element()).animationName).toBe("enter");

  await screen.getByRole("menuitem", { name: "Rename" }).click();
  const dialog = screen.getByRole("dialog", { name: "Rename" });
  await expect.element(dialog).toBeVisible();
  expect(getComputedStyle(dialog.element()).animationName).toBe("enter");

  await screen.getByRole("button", { name: "Close" }).click();
  await expect.poll(() => dialog.elements()).toHaveLength(0);
  // Both overlays switch off pointer events on the body while open, and their
  // exits overlap here; the last one out has to restore them.
  await expect.poll(() => getComputedStyle(document.body).pointerEvents).toBe("auto");
  await trigger.click();
  await expect.element(menu).toBeVisible();
});

it("acts once when a confirmation is double-clicked as it closes", async () => {
  const onDelete = vi.fn();
  const screen = await render(
    <AlertDialog defaultOpen>
      <AlertDialogContent aria-describedby={undefined}>
        <AlertDialogTitle>Delete this?</AlertDialogTitle>
        <AlertDialogAction onClick={onDelete}>Delete</AlertDialogAction>
      </AlertDialogContent>
    </AlertDialog>,
  );
  const dialog = screen.getByRole("alertdialog");
  await expect.element(dialog).toBeVisible();
  const action = screen.getByRole("button", { name: "Delete" }).element() as HTMLElement;

  action.click();
  await expect.poll(() => dialog.element().getAttribute("data-state")).toBe("closed");
  // Still on screen, still focused, on its way out.
  expect(action.isConnected).toBe(true);
  action.click();
  expect(onDelete).toHaveBeenCalledTimes(1);
  await expect.poll(() => dialog.elements()).toHaveLength(0);
});
