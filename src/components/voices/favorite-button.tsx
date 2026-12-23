import { Star } from "lucide-react";
import { IconButton } from "@/components/ui/button";
import { cn } from "@/lib/cn";
import { setFavoriteVoice } from "@/stores/voices";
import type { Voice } from "@/types";

export interface FavoriteButtonProps {
  voice: Voice;
  tabIndex?: number;
  className?: string;
}

export function FavoriteButton({ voice, tabIndex, className }: FavoriteButtonProps) {
  const { name, favorite } = voice;
  return (
    <IconButton
      icon={Star}
      label={favorite ? `Remove ${name} from favourites` : `Add ${name} to favourites`}
      pressed={favorite}
      size="sm"
      tabIndex={tabIndex}
      onClick={() => void setFavoriteVoice(voice, !favorite)}
      className={cn("text-ink-3", favorite && "text-warning hover:text-warning [&_svg]:fill-current", className)}
    />
  );
}
