const { execFile } = require('node:child_process');

// Use the operating system's optional smartmontools installation. Do not wake
// standby ATA disks or launch device self-tests.
module.exports = async function smart(source) {
  if (!source.disk) return null;
  await source.verify();
  const { name, dir } = source.disk;
  // Explicit backends avoid smartctl's automatic RAID/USB backend selection.
  const type = name.startsWith('nvme') ? 'nvme' : dir.includes('/ata') ? 'sat' : 'scsi';
  if (!/^(sd[a-z]+|nvme\d+n\d+)$/.test(name)) return null;
  const file = `/dev/${name}`;
  const output = await new Promise((resolve) => {
    execFile('/usr/sbin/smartctl', ['--all', '--json', '--nocheck=standby', `--device=${type}`, file], {
      timeout: 8000, maxBuffer: 512 * 1024,
    }, (_error, stdout) => resolve(stdout));
  });
  await source.verify();
  if (!output) return null;
  const data = JSON.parse(output);
  const passed = typeof data.smart_status?.passed === 'boolean' ? data.smart_status.passed : null;
  const temperature = Number.isFinite(data.temperature?.current) ? data.temperature.current : null;
  const hours = Number.isFinite(data.power_on_time?.hours) ? data.power_on_time.hours : null;
  return passed === null && temperature === null && hours === null ? null : { passed, temperature, hours };
};
