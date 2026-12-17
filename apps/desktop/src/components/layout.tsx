// The window's own building blocks on top of shadcn/ui: titled sections of
// rows, icon buttons with tooltips, and a confirmation dialog.

import type { ReactNode } from "react";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

export function Section(props: {
  title?: string;
  description?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="flex flex-col gap-2">
      {(props.title || props.actions) && (
        <header className="flex items-end gap-3">
          <div className="flex-1">
            {props.title && (
              <h2 className="font-heading text-xs font-semibold tracking-wider text-muted-foreground uppercase">
                {props.title}
              </h2>
            )}
            {props.description && (
              <p className="mt-1 text-xs text-muted-foreground">{props.description}</p>
            )}
          </div>
          {props.actions && <div className="flex gap-1">{props.actions}</div>}
        </header>
      )}
      <div className="divide-y border">{props.children}</div>
    </section>
  );
}

export function Row(props: {
  title: ReactNode;
  subtitle?: ReactNode;
  prefix?: ReactNode;
  actions?: ReactNode;
  /** Lets the subtitle be selected, for text to copy. */
  selectable?: boolean;
  muted?: boolean;
  className?: string;
  /** Makes the whole row a control, as a label for the control inside. */
  htmlFor?: string;
}) {
  const Text = props.htmlFor ? "label" : "div";
  return (
    <div className={cn("flex min-h-12 items-center gap-3 px-3 py-2", props.className)}>
      {props.prefix && <div className="flex items-center gap-2">{props.prefix}</div>}
      <Text
        htmlFor={props.htmlFor}
        className={cn("min-w-0 flex-1 text-sm", props.muted && "opacity-50")}
      >
        <div>{props.title}</div>
        {props.subtitle && (
          <div
            className={cn(
              "text-xs break-words whitespace-pre-wrap text-muted-foreground",
              props.selectable && "cursor-text text-foreground select-text",
            )}
          >
            {props.subtitle}
          </div>
        )}
      </Text>
      {props.actions && <div className="flex shrink-0 items-center gap-1">{props.actions}</div>}
    </div>
  );
}

/** A small square button showing only an icon, named by its tooltip. */
export function IconButton(props: {
  label: string;
  children: ReactNode;
  onClick?: () => void;
  disabled?: boolean;
}) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={props.label}
          disabled={props.disabled}
          onClick={props.onClick}
        >
          {props.children}
        </Button>
      </TooltipTrigger>
      <TooltipContent>{props.label}</TooltipContent>
    </Tooltip>
  );
}

/** Asks before doing something that can't be undone. */
export function Confirm(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description: string;
  /** Each a button label and what it does; the first is the main one. */
  actions: [string, () => void][];
}) {
  return (
    <AlertDialog open={props.open} onOpenChange={props.onOpenChange}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{props.title}</AlertDialogTitle>
          <AlertDialogDescription>{props.description}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          {props.actions.map(([label, run]) => (
            <AlertDialogAction key={label} variant="destructive" onClick={run}>
              {label}
            </AlertDialogAction>
          ))}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
