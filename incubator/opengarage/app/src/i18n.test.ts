import { describe, expect, it } from 'vitest';
import { dicts, translate } from './i18n';
import { CHART_GROUPS, COST_CATEGORIES, DOC_CATEGORIES, FORMS, FUELS, SERVICE_KINDS } from './model';

const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
const keys = Object.keys(dicts.en);

describe('i18n', () => {
  it('has the same keys and placeholders in both languages', () => {
    expect(Object.keys(dicts.de).sort()).toEqual([...keys].sort());
    for (const k of keys) {
      const de = dicts.de[k as keyof typeof dicts.de];
      expect(de.trim(), k).not.toBe('');
      expect(vars(de), k).toEqual(vars(dicts.en[k as keyof typeof dicts.en]));
    }
  });

  it('fills placeholders', () => {
    expect(translate('en', 'dlgNew', { what: 'Cost' })).toBe('New: Cost');
    expect(translate('de', 'e.frame_invalid')).toContain('Rahmennummer');
  });

  it('labels every value the core and the forms use', () => {
    const need = [
      ...FUELS.map((x) => `fuel.${x}`), ...COST_CATEGORIES.map((x) => `cat.${x}`), ...SERVICE_KINDS.map((x) => `svc.${x}`), ...DOC_CATEGORIES.map((x) => `doccat.${x}`),
      ...CHART_GROUPS.map((x) => `grp.${x}`), ...['fuel', 'maintenance', 'repair', 'inspection', 'parts'].map((x) => `cat.${x}`),
      ...['overdue', 'due', 'soon', 'ok', 'unknown'].map((x) => `status.${x}`),
      ...['archive', 'manifest', 'entries', 'files', 'database', 'counts', 'documents'].map((x) => `step.${x}`), ...['ok', 'failed', 'skipped'].map((x) => `st.${x}`),
      ...['expired', 'expiring', 'valid', 'ok', 'missing', 'changed'].map((x) => `doc.${x}`),
      ...['no_baseline', 'no_date_baseline', 'no_km_baseline', 'no_readings', 'no_rate', 'no_distance'].map((x) => `reason.${x}`),
      ...['reference', 'partial', 'missed', 'no_full_before', 'no_distance'].map((x) => `fill.${x}`),
      ...['purchase', 'odometer', 'fuel', 'service', 'part'].map((x) => `src.${x}`),
      ...Object.values(FORMS).flat().map((f) => `f.${f.key}`),
      ...['archive_invalid', 'archive_unreadable', 'backup_invalid', 'confirm_required', 'db', 'document_changed', 'document_missing', 'exists', 'frame_invalid', 'interval_required',
        'invalid', 'invalid_choice', 'io', 'negative', 'no_folder', 'not_found', 'odometer_backwards', 'odometer_old_final', 'period_order', 'positive', 'required', 'schema_newer',
        'source_missing', 'source_not_file', 'source_too_large', 'target_not_empty', 'too_long', 'vin_chars', 'vin_length', 'year_range', 'desktop_only', 'outside_exports',
        'lead_range', 'link_other_vehicle', 'postpone_target', 'postpone_date', 'postpone_km', 'upgrade_backup', 'obd_invalid', 'obd_newer', 'obd_simulated', 'obd_assigned', 'obd_other_vin'].map((x) => `e.${x}`),
      ...['obd', 'bmw', 'coding', 'km.none', 'km.added', 'km.known', 'km.refused', 'st.stored', 'st.pending', 'st.permanent', 'st.active', 'st.none'].map((x) => `obd.${x}`),
    ];
    for (const k of need) expect(keys, k).toContain(k);
  });
});
