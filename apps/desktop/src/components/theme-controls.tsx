"use client"

import {
  themeFontOptions,
  type ThemeFont,
  type ThemeMode,
  type ThemeTemperature,
} from "@mp-lb/theme"
import { buttonVariants } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"

type ControlProps<T extends string> = {
  value: T
  onChange: (value: T) => void
}

function Choices<T extends string>({
  label,
  options,
  value,
  onChange,
}: ControlProps<T> & { label: string; options: readonly T[] }) {
  return (
    <Tabs
      value={value}
      onValueChange={(next) => {
        const choice = options.find((option) => option === next)
        if (choice) onChange(choice)
      }}
    >
      <TabsList aria-label={label}>
        {options.map((option) => (
          <TabsTrigger key={option} value={option} className="px-3">
            {option.charAt(0).toUpperCase() + option.slice(1)}
          </TabsTrigger>
        ))}
      </TabsList>
    </Tabs>
  )
}

export function ThemeModeSwitch(props: ControlProps<ThemeMode>) {
  return (
    <Choices {...props} label="Theme" options={["light", "dark", "auto"]} />
  )
}

export function ThemeToneSwitch(props: ControlProps<ThemeTemperature>) {
  return <Choices {...props} label="Tone" options={["cool", "warm", "noir"]} />
}

export function ThemeFontSwitch({ value, onChange }: ControlProps<ThemeFont>) {
  const selected = themeFontOptions.find((option) => option.id === value)

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        aria-label={selected ? `Font, ${selected.label}` : "Choose font"}
        className={buttonVariants({
          variant: "outline",
          className: "w-40 justify-between",
        })}
      >
        <span
          className={selected?.className}
          style={{ fontFamily: "var(--app-font-display)" }}
        >
          {selected?.label ?? "Choose font"}
        </span>
        <span
          aria-hidden="true"
          className="size-1.5 -translate-y-px rotate-45 border-r border-b"
        />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <DropdownMenuRadioGroup
          value={value}
          onValueChange={(next) => {
            const font = themeFontOptions.find((option) => option.id === next)
            if (font) onChange(font.id)
          }}
        >
          {themeFontOptions.map((option) => (
            <DropdownMenuRadioItem key={option.id} value={option.id}>
              <span
                className={option.className}
                style={{ fontFamily: "var(--app-font-display)" }}
              >
                {option.label}
              </span>
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
