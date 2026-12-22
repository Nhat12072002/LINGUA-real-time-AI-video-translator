import { cn } from "@/lib/cn";

/** Two voices, the second one an answer to the first. */
export function Logo({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 32 32" aria-hidden className={cn("size-5", className)}>
      <defs>
        <linearGradient id="lingua-logo" x1="4" y1="2" x2="28" y2="30" gradientUnits="userSpaceOnUse">
          <stop stopColor="#8b7cff" />
          <stop offset="1" stopColor="#5b48e0" />
        </linearGradient>
      </defs>
      <rect width="32" height="32" rx="8.5" fill="url(#lingua-logo)" />
      <g strokeWidth="3" strokeLinecap="round">
        <path stroke="#fff" d="M7.5 14v4M12.5 9v14" />
        <path stroke="#6ff0df" d="M19.5 12v8M24.5 14.5v3" />
      </g>
    </svg>
  );
}
