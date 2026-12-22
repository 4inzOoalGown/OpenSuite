#!/usr/bin/env bash
# exFAT, ext4 and mixed partition test images built with the real tools; see README "File system test images".
set -euo pipefail
export LC_ALL=C.UTF-8 TZ=UTC

for c in mkntfs ntfs-3g sfdisk sgdisk mkfs.exfat mount.exfat-fuse fusermount losetup mkfs.ext4 debugfs mount umount gzip sha256sum; do
  command -v "$c" >/dev/null || { echo "missing $c (apt-get install fdisk exfatprogs exfat-fuse e2fsprogs)" >&2; exit 1; }
done

dest=$(cd "${1:-$(dirname "$0")}" && pwd)
work=$(mktemp -d)
loop=""
cleanup() {
  mountpoint -q "$work/mnt" && { fusermount -u "$work/mnt" 2>/dev/null || umount "$work/mnt"; }
  [ -n "$loop" ] && losetup -d "$loop" 2>/dev/null
  rm -rf -- "$work"
}
trap cleanup EXIT
cd "$work"
mkdir in mnt
expected="$work/expected.tsv"
: > "$expected"

gen() { awk -v n="$1" -v c="$2" 'BEGIN { for (i = 1; i <= c; i++) printf "%s %06d openrecover test line\n", n, i }'; }
make() { gen "$2" "$3" > "in/$1"; }
expect() { printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$(stat -c %s "in/$4")" "$(sha256sum "in/$4" | cut -c1-64)" "$5" >> "$expected"; }
exfat_mount() { loop=$(losetup -f --show "$1"); mount.exfat-fuse "$loop" mnt; }
exfat_umount() { sync; fusermount -u mnt; losetup -d "$loop"; loop=""; }

# exfat.img: exFAT without partition table, 4 KiB clusters
img=exfat.img
truncate -s 8M "$img"
mkfs.exfat -q -c 4K -L OR-EXFAT "$img"
exfat_mount "$img"
make keep.txt xkeep 100
make victim.txt xvictim 300
make gap.txt xgap 100
make frag.txt xfrag 400
make small.txt xsmall 8
make contig.txt xcontig 900
make resume.txt xresume 200
make inold.txt xinold 150
make long.txt xlong 50
make newfile.txt xnewfile 320
make blocker.txt xblocker 60
mkdir mnt/New
cp in/keep.txt mnt/keep.txt
cp in/victim.txt mnt/victim.txt
cp in/gap.txt mnt/gap.txt
cp in/blocker.txt mnt/blocker.txt
sync
rm mnt/gap.txt
sync
cp in/frag.txt mnt/frag.txt
sync
mkdir -p mnt/Docs mnt/Old/Sub
cp in/small.txt mnt/small.txt
cp in/contig.txt mnt/Docs/contig.txt
cp in/resume.txt "mnt/Docs/Résumé final 2026.txt"
cp in/inold.txt mnt/Old/Sub/inold.txt
cp in/long.txt "mnt/A rather long file name for the exFAT tests.txt"
sync
rm mnt/victim.txt
sync
cp in/newfile.txt mnt/New/newfile.txt
sync
rm mnt/small.txt mnt/Docs/contig.txt "mnt/Docs/Résumé final 2026.txt" mnt/frag.txt "mnt/A rather long file name for the exFAT tests.txt"
rm -r mnt/Old
exfat_umount
expect "$img" 1 /small.txt small.txt intact
expect "$img" 1 /Docs/contig.txt contig.txt intact
expect "$img" 1 "/Docs/Résumé final 2026.txt" resume.txt intact
expect "$img" 1 /Old/Sub/inold.txt inold.txt intact
expect "$img" 1 "/A rather long file name for the exFAT tests.txt" long.txt intact
expect "$img" 1 /frag.txt frag.txt chain_lost
expect "$img" 1 /victim.txt victim.txt overwritten
expect "$img" 1 /keep.txt keep.txt live
expect "$img" 1 /New/newfile.txt newfile.txt live
expect "$img" 1 /blocker.txt blocker.txt live

# mbr-mixed.img: MBR with exFAT (primary), ext4 (logical in an extended partition) and a primary
# partition that extends beyond the end of the image (the image is cut after partitioning)
img=mbr-mixed.img
truncate -s 28M "$img"
sfdisk -q "$img" <<'TABLE'
label: dos
start=2048, size=16384, type=7
start=18432, size=18432, type=5
start=38912, size=16384, type=83
start=20480, size=16384, type=83
TABLE
truncate -s 8M exfat.part
mkfs.exfat -q -c 4K -L OR-MIXED exfat.part
exfat_mount exfat.part
make mphoto.txt mphoto 120
make mlive.txt mlive 30
cp in/mphoto.txt mnt/photo.txt
cp in/mlive.txt mnt/live.txt
sync
rm mnt/photo.txt
exfat_umount
dd if=exfat.part of="$img" bs=512 seek=2048 conv=notrunc status=none
expect "$img" 1 /photo.txt mphoto.txt intact
expect "$img" 1 /live.txt mlive.txt live

truncate -s 8M ext4.part
mkfs.ext4 -q -F -b 1024 -g 2048 -N 256 -L OR-EXT4 -U 0f0e0d0c-0b0a-0908-0706-050403020100 -E lazy_itable_init=0 ext4.part
mount -o loop ext4.part mnt
make ekeep.txt ekeep 40
make ereport.txt ereport 300
make edeep.txt edeep 20
make egone.txt egone 200
make ekept.txt ekept 500
make erenamed.txt erenamed 30
make einold.txt einold 60
: > in/esparse.bin
for i in $(seq 0 2 40); do gen "esparse$i" 30 | head -c 1024 | dd of=in/esparse.bin bs=1024 seek="$i" conv=notrunc status=none; done
truncate -s 42K in/esparse.bin
mkdir -p mnt/Docs/sub mnt/Old
cp in/ekeep.txt mnt/keep.txt
cp in/ereport.txt mnt/Docs/report.txt
cp in/edeep.txt mnt/Docs/sub/deep.txt
cp in/egone.txt mnt/gone.txt
cp in/ekept.txt mnt/kept-extents.txt
cp --sparse=always in/esparse.bin mnt/sparse.bin
cp in/erenamed.txt mnt/before.txt
cp in/einold.txt mnt/Old/inold.txt
sync
rm mnt/gone.txt
rm -r mnt/Old
mv mnt/before.txt mnt/after.txt
sync
umount mnt
debugfs -w -R "rm /kept-extents.txt" ext4.part >/dev/null 2>&1
debugfs -w -R "rm /sparse.bin" ext4.part >/dev/null 2>&1
debugfs -w -R "ln /keep.txt /alias.txt" ext4.part >/dev/null 2>&1
debugfs -w -R "unlink /alias.txt" ext4.part >/dev/null 2>&1
dd if=ext4.part of="$img" bs=512 seek=20480 conv=notrunc status=none
truncate -s 24M "$img"
expect "$img" 5 /keep.txt ekeep.txt live
expect "$img" 5 /Docs/report.txt ereport.txt live
expect "$img" 5 /Docs/sub/deep.txt edeep.txt live
expect "$img" 5 /after.txt erenamed.txt live
expect "$img" 5 /gone.txt egone.txt wiped
expect "$img" 5 /Old/inold.txt einold.txt wiped
expect "$img" 5 /kept-extents.txt ekept.txt orphan
expect "$img" 5 /sparse.bin esparse.bin intact

# gpt-trunc.img: GPT with an exFAT partition; the image is cut so that the backup GPT header is lost
img=gpt-trunc.img
truncate -s 8M "$img"
sgdisk -n 1:2048:+5M -t 1:0700 -c 1:OR-GPTX "$img" >/dev/null 2>&1
truncate -s 5M exfat2.part
mkfs.exfat -q -c 4K -L OR-GPTX exfat2.part
dd if=exfat2.part of="$img" bs=512 seek=2048 conv=notrunc status=none
truncate -s 7M "$img"

# ntfs-attrlist.img: NTFS without partition table; hard links with long names force an
# $ATTRIBUTE_LIST, then appending into 1-cluster holes splits $DATA into an extension record
img=ntfs-attrlist.img
truncate -s 16M "$img"
mkntfs -q -F -f -c 4096 -L OR-ATTRLIST "$img" >/dev/null 2>&1
ntfs-3g "$img" mnt
make nlinked.txt nlinked 34000
make nlive.txt nlive 20
mkdir mnt/h
head -c 20000 in/nlinked.txt > mnt/linked.txt
long=$(printf 'L%.0s' $(seq 1 200))
ln mnt/linked.txt "mnt/${long}1.txt"
ln mnt/linked.txt "mnt/${long}2.txt"
for i in $(seq 1 1200); do head -c 4096 /dev/zero > "mnt/h/$i"; done
sync
free=$(df -B1 --output=avail mnt | tail -1)
head -c $(( free - 16 * 1024 )) /dev/zero > mnt/filler.bin
sync
for i in $(seq 1 2 1200); do rm "mnt/h/$i"; done
sync
tail -c +20001 in/nlinked.txt >> mnt/linked.txt
cp in/nlive.txt mnt/live.txt
sync
rm mnt/linked.txt "mnt/${long}1.txt" "mnt/${long}2.txt"
sync
fusermount -u mnt
expect "$img" 1 /linked.txt nlinked.txt attrlist
expect "$img" 1 /live.txt nlive.txt live

images="exfat.img mbr-mixed.img gpt-trunc.img ntfs-attrlist.img"
for i in $images; do gzip -9 -n -c "$i" > "$dest/$i.gz"; done
{ printf 'image\tpartition\tpath\tsize\tsha256\tstate\n'; cat "$expected"; } > "$dest/expected-more.tsv"
{
  echo "built $(date -u +%Y-%m-%dT%H:%M:%SZ) on $(uname -sr)"
  dpkg-query -W -f '${Package} ${Version}\n' fdisk gdisk exfatprogs exfat-fuse e2fsprogs ntfs-3g 2>/dev/null || true
} > "$dest/tools-more.txt"
ls -l "$dest"
