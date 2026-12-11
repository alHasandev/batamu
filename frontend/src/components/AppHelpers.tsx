import { Text, type JSX } from "nsh";
import { AlertBanner, AppButton, Card } from "./ui";
import { id } from "../i18n/id";

export { AlertBanner, AppButton };

export function AppShellFallback(): JSX.Element {
  return (
    <Card>
      <Text class="text-sm text-slate-600">{id.common.loading}</Text>
    </Card>
  );
}
