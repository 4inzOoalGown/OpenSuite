#!/usr/bin/env bash
# Test images built with the real file system tools; see README "File system test images".
set -euo pipefail
export LC_ALL=C.UTF-8 MTOOLS_SKIP_CHECK=1 TZ=UTC

for c in sfdisk sgdisk mkfs.vfat mcopy mdel mdeltree mmd mkntfs ntfs-3g fusermount gzip sha256sum; do
  command -v "$c" >/dev/null || { echo "missing $c (apt-get install fdisk gdisk dosfstools mtools ntfs-3g)" >&2; exit 1; }
done

dest=$(cd "${1:-$(dirname "$0")}" && pwd)
work=$(mktemp -d)
trap 'mountpoint -q "$work/mnt" && fusermount -u "$work/mnt"; rm -rf -- "$work"' EXIT
cd "$work"
mkdir in mnt
expected="$work/expected.tsv"
: > "$expected"

gen() { awk -v n="$1" -v c="$2" 'BEGIN { for (i = 1; i <= c; i++) printf "%s %06d openrecover test line\n", n, i }'; }
make() { gen "$2" "$3" > "in/$1"; }
expect() { printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$(stat -c %s "in/$4")" "$(sha256sum "in/$4" | cut -c1-64)" "$5" >> "$expected"; }
hint_unknown() { printf '\xff\xff\xff\xff' | dd of="$1" bs=1 seek=$(( $2 + 512 + 492 )) conv=notrunc status=none; }

# mbr-fat.img: MBR, FAT32 primary (512 B clusters) and FAT16 in a logical partition
img=mbr-fat.img
truncate -s 52M "$img"
sfdisk -q "$img" <<'EOF'
label: dos
start=2048, size=81920, type=c
start=86016, size=16384, type=5
start=88064, size=14336, type=6
EOF
p1=$((2048 * 512))
p5=$((88064 * 512))
mkfs.vfat -F 32 -s 1 -n OR-FAT32 --offset=2048 -h 2048 -i 0A0B0C0D "$img" 40960 >/dev/null
mkfs.vfat -F 16 -s 2 -n OR-FAT16 --offset=88064 -h 2048 -i 01020304 "$img" 7168 >/dev/null
f="$img@@$p1"
mmd -i "$f" ::/Docs ::/New
make victim.txt victim 220
make gap.txt gap 110
make keep.txt keep 90
mcopy -i "$f" in/victim.txt in/gap.txt in/keep.txt ::/
mdel -i "$f" ::/gap.txt
hint_unknown "$img" "$p1"
make frag.txt frag 180
mcopy -i "$f" in/frag.txt ::/
make small.txt small 8
make contig.txt contig 600
make resume.txt resume 140
make inold.txt inold 70
mcopy -i "$f" in/small.txt ::/
mcopy -i "$f" in/contig.txt ::/Docs/
mcopy -i "$f" in/resume.txt "::/Docs/Résumé final 2026.txt"
mmd -i "$f" ::/Old ::/Old/Sub
mcopy -i "$f" in/inold.txt ::/Old/Sub/
mdel -i "$f" ::/small.txt ::/Docs/contig.txt "::/Docs/Résumé final 2026.txt" ::/frag.txt ::/victim.txt
mdeltree -i "$f" ::/Old
hint_unknown "$img" "$p1"
make newfile.txt newfile 220
mcopy -i "$f" in/newfile.txt ::/New/
expect "$img" 1 /small.txt small.txt intact
expect "$img" 1 /Docs/contig.txt contig.txt intact
expect "$img" 1 "/Docs/Résumé final 2026.txt" resume.txt intact
expect "$img" 1 /Old/Sub/inold.txt inold.txt intact
expect "$img" 1 /frag.txt frag.txt fragmented
expect "$img" 1 /victim.txt victim.txt overwritten
expect "$img" 1 /keep.txt keep.txt live
expect "$img" 1 /New/newfile.txt newfile.txt live
f="$img@@$p5"
make notes.txt notes 50
make bericht.txt bericht 300
make live16.txt live16 40
mcopy -i "$f" in/notes.txt in/live16.txt ::/
mcopy -i "$f" in/bericht.txt "::/Bericht März.txt"
mdel -i "$f" ::/notes.txt "::/Bericht März.txt"
expect "$img" 5 /notes.txt notes.txt intact
expect "$img" 5 "/Bericht März.txt" bericht.txt intact
expect "$img" 5 /live16.txt live16.txt live

# gpt-ntfs.img: GPT, NTFS (4 KiB clusters) and an EFI system partition with FAT16
img=gpt-ntfs.img
truncate -s 44M "$img"
sgdisk -n 1:2048:+32M -t 1:0700 -c 1:OR-NTFS -n 2:67584:+8M -t 2:ef00 -c 2:EFI "$img" >/dev/null 2>&1
first2=67584
truncate -s 32M ntfs.part
mkntfs -q -F -f -c 4096 -L OR-NTFS -p 2048 -H 255 -S 63 ntfs.part >/dev/null 2>&1
ntfs-3g ntfs.part mnt
mkdir -p mnt/Docs mnt/Old/Sub
make tiny.txt tiny 4
make ncontig.bin ncontig 1800
make nfrag.txt nfrag 1100
make spacer.txt spacer 500
make nresume.txt nresume 300
make ninold.txt ninold 200
make nvictim.txt nvictim 1800
make nkeep.txt nkeep 100
make sacrifice.txt sacrifice 30
cp in/sacrifice.txt mnt/sacrifice.txt
cp in/tiny.txt mnt/tiny.txt
cp in/ncontig.bin mnt/Docs/contig.bin
head -c 20350 in/nfrag.txt > mnt/frag.txt
sync
cp in/spacer.txt mnt/spacer.txt
sync
tail -c +20351 in/nfrag.txt >> mnt/frag.txt
cp in/nresume.txt "mnt/Docs/Résumé final 2026.txt"
cp in/ninold.txt mnt/Old/Sub/inold.txt
cp in/nvictim.txt mnt/victim.txt
cp in/nkeep.txt mnt/keep.txt
sync
rm mnt/sacrifice.txt mnt/victim.txt
sync
free=$(df -B1 --output=avail mnt | tail -1)
head -c $(( free - 512 * 1024 )) /dev/zero > mnt/filler.bin
sync
rm mnt/tiny.txt mnt/Docs/contig.bin mnt/frag.txt "mnt/Docs/Résumé final 2026.txt"
rm -r mnt/Old
sync
fusermount -u mnt
dd if=ntfs.part of="$img" bs=512 seek=2048 conv=notrunc status=none
mkfs.vfat -F 16 -s 1 -n EFI --offset="$first2" -h "$first2" -i 05060708 "$img" 8192 >/dev/null
expect "$img" 1 /tiny.txt tiny.txt intact
expect "$img" 1 /Docs/contig.bin ncontig.bin intact
expect "$img" 1 /frag.txt nfrag.txt intact
expect "$img" 1 "/Docs/Résumé final 2026.txt" nresume.txt intact
expect "$img" 1 /Old/Sub/inold.txt ninold.txt intact
expect "$img" 1 /victim.txt nvictim.txt overwritten
expect "$img" 1 /keep.txt nkeep.txt live
expect "$img" 1 /spacer.txt spacer.txt live

# ntfs-whole.img: NTFS without a partition table, one deleted file spread over many runs
img=ntfs-whole.img
truncate -s 16M "$img"
mkntfs -q -F -f -c 4096 -L OR-WHOLE "$img" >/dev/null 2>&1
ntfs-3g "$img" mnt
mkdir mnt/h
for i in $(seq 1 400); do head -c 4096 /dev/zero > "mnt/h/$i"; done
sync
free=$(df -B1 --output=avail mnt | tail -1)
head -c $(( free - 64 * 1024 )) /dev/zero > mnt/filler.bin
sync
for i in $(seq 1 2 400); do rm "mnt/h/$i"; done
sync
make many.txt many 16000
cp in/many.txt mnt/many.txt
sync
rm mnt/many.txt
sync
fusermount -u mnt
expect "$img" 1 /many.txt many.txt intact

# floppy-fat12.img: FAT12 without a partition table
img=floppy-fat12.img
mkfs.vfat -C -F 12 -n OR-FLOPPY -i 0F0E0D0C "$img" 1440 >/dev/null
make photo.txt photo 400
make readme.txt readme 20
mcopy -i "$img" in/photo.txt "::/Holiday photo list.txt"
mcopy -i "$img" in/readme.txt ::/README.TXT
mdel -i "$img" "::/Holiday photo list.txt"
expect "$img" 1 "/Holiday photo list.txt" photo.txt intact
expect "$img" 1 /README.TXT readme.txt live

for i in mbr-fat.img gpt-ntfs.img ntfs-whole.img floppy-fat12.img; do gzip -9 -n -c "$i" > "$dest/$i.gz"; done
{ printf 'image\tpartition\tpath\tsize\tsha256\tstate\n'; cat "$expected"; } > "$dest/expected.tsv"
{
  echo "built $(date -u +%Y-%m-%dT%H:%M:%SZ) on $(uname -sr)"
  dpkg-query -W -f '${Package} ${Version}\n' fdisk gdisk dosfstools mtools ntfs-3g 2>/dev/null || true
} > "$dest/tools.txt"
ls -l "$dest"
