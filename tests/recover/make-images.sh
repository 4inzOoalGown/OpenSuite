#!/usr/bin/env bash
# Testabbilder für OpenRecover. Linux, als root.
# Pakete: dosfstools mtools ntfs-3g exfatprogs exfat-fuse fdisk e2fsprogs
# Ergebnis: tests/recover/images/*.img.gz
set -euo pipefail
cd "$(dirname "$0")"
FX=../fixtures
OUT=images
W=$(mktemp -d)
MNT=$W/mnt
mkdir -p "$OUT" "$MNT"
trap 'umount "$MNT" 2>/dev/null || true; losetup -D 2>/dev/null || true; rm -rf "$W"' EXIT

filler() { head -c "$2" /dev/zero | tr '\0' "$3" > "$W/$1"; }
filler f1.bin 16384 A
filler f2.bin 16384 B
filler f3.bin 16384 C
filler f4.bin 16384 D

fill_mounted() {
  mkdir -p "$1/Projekt"
  cp $FX/liste.xlsx $FX/notiz.md "$1/"
  cp $FX/foto.jpg "$1/Baustellenfoto Seestrasse.jpg"
  cp $FX/skizze.png $FX/plan.pdf $FX/clip.mp4 "$1/"
  cp $FX/offerte.docx "$1/Projekt/"
  cp $W/f1.bin $W/f2.bin $W/f3.bin $W/f4.bin "$1/"
  sync
  rm "$1/f1.bin" "$1/f3.bin"
  sync
  cp $FX/foto.jpg "$1/fragmentiert.jpg"
  sync
  rm "$1/Baustellenfoto Seestrasse.jpg" "$1/skizze.png" "$1/plan.pdf" "$1/clip.mp4" "$1/Projekt/offerte.docx" "$1/fragmentiert.jpg"
  sync
}

# FAT32 (mtools, ohne Mount)
rm -f $W/fat32.img; truncate -s 64M $W/fat32.img
mkfs.vfat -F 32 -n OSFAT32 $W/fat32.img >/dev/null
export MTOOLS_SKIP_CHECK=1
M="-i $W/fat32.img"
mmd $M ::/Projekt
mcopy $M $FX/liste.xlsx $FX/notiz.md ::/
mcopy $M $FX/foto.jpg "::/Baustellenfoto Seestrasse.jpg"
mcopy $M $FX/skizze.png $FX/plan.pdf $FX/clip.mp4 ::/
mcopy $M $FX/offerte.docx ::/Projekt/
mcopy $M $W/f1.bin $W/f2.bin $W/f3.bin $W/f4.bin ::/
mdel $M ::/f1.bin ::/f3.bin
# FSInfo: nächster freier Cluster = 2, damit die Lücken belegt werden
printf '\x02\x00\x00\x00' | dd of=$W/fat32.img bs=1 seek=$((512+492)) conv=notrunc status=none
mcopy $M $FX/foto.jpg ::/fragmentiert.jpg
mdel $M "::/Baustellenfoto Seestrasse.jpg" ::/skizze.png ::/plan.pdf ::/clip.mp4 ::/Projekt/offerte.docx ::/fragmentiert.jpg
gzip -9 -n -c $W/fat32.img > $OUT/fat32.img.gz

# exFAT (exfat-fuse über Loop-Gerät)
truncate -s 64M $W/exfat.img
mkfs.exfat -L OSEXFAT $W/exfat.img >/dev/null
L=$(losetup -f --show $W/exfat.img)
mount.exfat-fuse "$L" "$MNT" >/dev/null
fill_mounted "$MNT"
umount "$MNT"; losetup -d "$L"
gzip -9 -n -c $W/exfat.img > $OUT/exfat.img.gz

# NTFS (ntfs-3g)
truncate -s 64M $W/ntfs.img
mkntfs -F -q -Q -L OSNTFS $W/ntfs.img >/dev/null 2>&1
ntfs-3g $W/ntfs.img "$MNT"
fill_mounted "$MNT"
umount "$MNT"
gzip -9 -n -c $W/ntfs.img > $OUT/ntfs.img.gz

# ext4 (Kernel)
truncate -s 64M $W/ext4.img
mkfs.ext4 -q -L OSEXT4 -E lazy_itable_init=0,lazy_journal_init=0 $W/ext4.img
mount -o loop $W/ext4.img "$MNT"
fill_mounted "$MNT"
umount "$MNT"
gzip -9 -n -c $W/ext4.img > $OUT/ext4.img.gz

# Datenträger mit GPT: FAT32, NTFS, ext4
part() {
  truncate -s 32M $W/$1.img
  case $1 in
    p1) mkfs.vfat -F 32 -n TEILA $W/p1.img >/dev/null; mcopy -i $W/p1.img $FX/skizze.png $FX/notiz.md ::/; mdel -i $W/p1.img ::/skizze.png ;;
    p2) mkntfs -F -q -Q -L TEILB $W/p2.img >/dev/null 2>&1; ntfs-3g $W/p2.img "$MNT"; cp $FX/plan.pdf $FX/icon.png "$MNT/"; sync; rm "$MNT/plan.pdf"; umount "$MNT" ;;
    p3) mkfs.ext4 -q -L TEILC $W/p3.img; mount -o loop $W/p3.img "$MNT"; cp $FX/liste.xlsx "$MNT/"; umount "$MNT" ;;
  esac
}
part p1; part p2; part p3
truncate -s 100M $W/disk.img
sfdisk -q $W/disk.img <<EOF
label: gpt
start=2048, size=65536, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7, name="Daten A"
start=67584, size=65536, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7, name="Daten B"
start=133120, size=65536, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, name="Linux"
EOF
dd if=$W/p1.img of=$W/disk.img bs=512 seek=2048 conv=notrunc status=none
dd if=$W/p2.img of=$W/disk.img bs=512 seek=67584 conv=notrunc status=none
dd if=$W/p3.img of=$W/disk.img bs=512 seek=133120 conv=notrunc status=none
gzip -9 -n -c $W/disk.img > $OUT/disk-gpt.img.gz

# Datenträger mit MBR: FAT32 und NTFS
truncate -s 72M $W/mbr.img
sfdisk -q $W/mbr.img <<EOF
label: dos
start=2048, size=65536, type=c
start=67584, size=65536, type=7
EOF
dd if=$W/p1.img of=$W/mbr.img bs=512 seek=2048 conv=notrunc status=none
dd if=$W/p2.img of=$W/mbr.img bs=512 seek=67584 conv=notrunc status=none
gzip -9 -n -c $W/mbr.img > $OUT/disk-mbr.img.gz

# Partitionstabelle verloren: GPT vorne und hinten gelöscht
cp $W/disk.img $W/lost.img
dd if=/dev/zero of=$W/lost.img bs=512 count=34 conv=notrunc status=none
dd if=/dev/zero of=$W/lost.img bs=512 seek=$((100*2048-33)) count=33 conv=notrunc status=none
gzip -9 -n -c $W/lost.img > $OUT/lost-partitions.img.gz

ls -la $OUT
