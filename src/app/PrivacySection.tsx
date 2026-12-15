import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Group, Note, Row, RowText, Section } from "@/components/settings";
import { Button } from "@/components/ui/button";
import {
  chooseOriginalRecordingsFolder,
  errorMessage,
  type Settings,
  type SettingsPatch,
} from "../lib/ipc";
import { DeleteTranscriptsSetting } from "./DeleteTranscriptsSetting";
import { HistoryStorageSetting } from "./HistoryStorageSetting";
import { ToggleRow } from "./ToggleRow";

interface PrivacySectionProps {
  settings: Settings;
  apply: (settings: Settings) => void;
  update: (patch: SettingsPatch) => Promise<void>;
}

export function PrivacySection({ settings, update, apply }: PrivacySectionProps) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const never = settings.privacy.history === "never";
  const folder = never ? null : settings.privacy.originalRecordingsFolder;

  const setSaving = async (enabled: boolean) => {
    setBusy(true);
    setError(null);
    try {
      if (enabled) {
        apply(await chooseOriginalRecordingsFolder());
      } else {
        await update({ privacy: { originalRecordingsFolder: null } });
      }
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Section headingId="privacy-heading" title={t("settings.privacy")}>
        <Group>
          <ToggleRow
            label={t("privacy.privacyMode")}
            description={t("privacy.privacyModeBody")}
            checked={settings.privacy.privacyMode}
            onChange={(privacyMode) => void update({ privacy: { privacyMode } })}
          />
          <ToggleRow
            label={t("contextAwareness.title")}
            description={t("contextAwareness.body")}
            checked={settings.privacy.contextAwareness}
            onChange={(contextAwareness) => void update({ privacy: { contextAwareness } })}
          />
          <ToggleRow
            label={t("privacy.saveOriginals")}
            description={t(never ? "privacy.originalsDisabled" : "privacy.originalsBody")}
            checked={!!folder}
            disabled={never || busy}
            onChange={(enabled) => void setSaving(enabled)}
          />
          {folder && (
            <Row>
              <RowText
                title={t("privacy.originalsFolder")}
                description={<bdi className="select-text [overflow-wrap:anywhere]">{folder}</bdi>}
              />
              <Button disabled={busy} onClick={() => void setSaving(true)}>
                {t("privacy.changeFolder")}
              </Button>
            </Row>
          )}
        </Group>
        {error && (
          <Note role="alert" className="text-destructive">
            {error}
          </Note>
        )}
      </Section>
      <HistoryStorageSetting value={settings.privacy.history} />
      <DeleteTranscriptsSetting disabled={never} />
    </>
  );
}
