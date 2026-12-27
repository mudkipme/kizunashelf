import { Trans } from "@lingui/react/macro";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { HouseIcon } from "lucide-react";

import { invalidateSmartListData } from "@/api/invalidate-smart-list-data";
import { setHomeVisibility } from "@/api/smart-lists";
import { Button } from "@/components/ui/button";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import type { SmartListDetail } from "@/types/api";

type HomeToggleProps = { list: SmartListDetail; disabled?: boolean };

function useHomeToggle(list: SmartListDetail) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => setHomeVisibility(list.id, list.revision, !list.showOnHome),
    onSuccess: () => invalidateSmartListData(queryClient),
    onError: () => {
      // The global mutation handler shows the error; still refresh the toggle
      // so it reflects the server's actual state.
      void invalidateSmartListData(queryClient);
    },
  });
}

function HomeToggleLabel({ list }: { list: SmartListDetail }) {
  return list.showOnHome ? <Trans>Remove from Home</Trans> : <Trans>Add to Home</Trans>;
}

export function HomeToggle({
  list,
  disabled,
  className,
}: HomeToggleProps & { className?: string }) {
  const toggle = useHomeToggle(list);
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      className={className}
      disabled={disabled || toggle.isPending}
      onClick={() => toggle.mutate()}
    >
      <HouseIcon data-icon="inline-start" />
      <HomeToggleLabel list={list} />
    </Button>
  );
}

/// The same switch as an entry of a list's actions menu.
export function HomeToggleMenuItem({ list, disabled }: HomeToggleProps) {
  const toggle = useHomeToggle(list);
  return (
    <DropdownMenuItem disabled={disabled || toggle.isPending} onSelect={() => toggle.mutate()}>
      <HouseIcon />
      <HomeToggleLabel list={list} />
    </DropdownMenuItem>
  );
}
