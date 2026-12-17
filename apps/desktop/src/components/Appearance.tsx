import { useTheme } from "@mp-lb/theme";
import { Row, Section } from "./layout";
import { ThemeFontSwitch, ThemeModeSwitch, ThemeToneSwitch } from "./theme-controls";

export function Appearance() {
  const { theme, setTheme, themeTemperature, setThemeTemperature, themeFont, setThemeFont } = useTheme();

  return (
    <Section title="Appearance">
      <Row
        title="Theme"
        subtitle="Auto follows your system."
        actions={<ThemeModeSwitch value={theme} onChange={setTheme} />}
      />
      <Row
        title="Tone"
        subtitle="Noir increases contrast."
        actions={<ThemeToneSwitch value={themeTemperature} onChange={setThemeTemperature} />}
      />
      <Row
        title="Font"
        actions={<ThemeFontSwitch value={themeFont} onChange={setThemeFont} />}
      />
    </Section>
  );
}
