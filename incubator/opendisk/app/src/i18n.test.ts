import { describe, expect, it } from 'vitest';
import { dicts, translate } from './i18n';

const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

describe('i18n', () => {
  it('has the same keys and placeholders in every language', () => {
    const keys = Object.keys(dicts.en);
    expect(Object.keys(dicts.de).sort()).toEqual([...keys].sort());
    for (const k of keys) {
      expect(dicts.de[k as keyof typeof dicts.de].trim(), k).not.toBe('');
      expect(vars(dicts.de[k as keyof typeof dicts.de]), k).toEqual(vars(dicts.en[k as keyof typeof dicts.en]));
    }
  });

  it('fills placeholders', () => {
    const k = (Object.keys(dicts.en) as (keyof typeof dicts.en)[]).find((x) => vars(dicts.en[x]).length > 0)!;
    const filled = Object.fromEntries(vars(dicts.en[k]).map((v) => [v, 'X']));
    expect(translate('en', k, filled)).not.toMatch(/\{\w+\}/);
  });
});

describe('reason codes and partition kinds', () => {
  it('translates every reason code the core emits', () => {
    for (const c of ['not_reported', 'not_mounted', 'no_sensor', 'needs_root', 'needs_admin', 'not_nvme', 'not_ata', 'write_handle', 'unsupported', 'os_error', 'invalid_data', 'platform', 'not_installed', 'standby', 'timeout']) {
      expect(Object.keys(dicts.en)).toContain(`reason.${c}`);
    }
  });
  it('translates every partition kind the core emits', () => {
    for (const k of ['efi', 'msr', 'basic', 'recovery', 'ldm-metadata', 'ldm-data', 'spaces', 'linux', 'linux-swap', 'linux-lvm', 'linux-raid', 'linux-root', 'linux-home', 'bios-boot', 'apfs', 'hfs', 'extended', 'gpt-protective', 'ntfs-exfat', 'fat32', 'fat16', 'fat12', 'other']) {
      expect(Object.keys(dicts.de)).toContain(`ptype.${k}`);
    }
  });
});

describe('origins', () => {
  it('translates every origin id the core emits', () => {
    for (const o of ['sysfs', 'nvme_class', 'hwmon', 'udev', 'smartctl', 'nvme_log', 'ata_smart', 'ioctl_storage', 'ioctl_temperature', 'ioctl_layout', 'wmi_physical_disk', 'wmi_reliability']) {
      expect(Object.keys(dicts.de)).toContain(`origin.${o}`);
    }
    for (const s of ['passed', 'failed', 'healthy', 'warning', 'unhealthy', 'unknown']) expect(Object.keys(dicts.de)).toContain(`status.${s}`);
  });
});

describe('assessment', () => {
  it('translates every level, action, trend and subject the core emits', () => {
    const want = [
      ...['good', 'watch', 'act', 'not_assessable'].flatMap((x) => [`level.${x}`, `line.${x}`]),
      ...['replace', 'cool', 'observe', 'keep_backup'].map((x) => `do.${x}`),
      ...['steady', 'no_history'].map((x) => `trend.${x}`),
      ...['warning_bits', 'spare', 'spare_threshold', 'percentage_used', 'media_errors', 'thresholds', 'reallocated', 'pending', 'offline', 'self_assessment', 'smart', 'temperature', 'temperature_limits'].map((x) => `subject.${x}`),
    ];
    for (const k of want) expect(Object.keys(dicts.de)).toContain(k);
  });
});
