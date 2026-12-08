<div align="center">

<sub>[English](README.en.md) · [Deutsch](README.md) · [Español](README.es.md) · **Français**</sub>

<img src="build/icon.png" alt="" width="96">

# OpenSuite

**26 outils de planification, fichiers, technique et 3D réunis dans un lanceur. Depuis une clé USB, sans installation.**

[![Version](https://img.shields.io/github/v/release/4inzOoalGown/OpenSuite?style=flat-square&color=c8834f&label=version)](https://github.com/4inzOoalGown/OpenSuite/releases/latest)
[![Application web](https://img.shields.io/badge/application%20web-ouvrir%20dans%20le%20navigateur-c8834f?style=flat-square)](https://4inzooalgown.github.io/OpenSuite/)
[![Windows portable](https://img.shields.io/badge/Windows-portable-0078D6?style=flat-square)](#télécharger)
[![Licence : GPL-3.0-or-later](https://img.shields.io/badge/licence-GPL--3.0--or--later-lightgrey?style=flat-square)](#licence)

<a href="https://4inzooalgown.github.io/OpenSuite/"><img src="docs/screenshot.png" alt="La bibliothèque d'OpenSuite : le convertisseur de fichiers présenté comme une plaque signalétique, et en dessous les programmes par domaine" width="860"></a>

</div>

OpenSuite fonctionne comme un lanceur de jeux : on ouvre la bibliothèque, on choisit un programme, on clique sur **Démarrer**, et il s'ouvre dans sa propre fenêtre. Tous les programmes partagent le même design et les mêmes réglages.

> L'application elle-même est en allemand, et plusieurs outils suivent les normes suisses (NIBT).

- **Portable :** copier le dossier `OpenSuite` sur une clé USB et lancer `OpenSuite.exe`. Aucune installation ; toutes les données (réglages, bibliothèque de luminaires) se trouvent dans le dossier `Daten` à côté.
- **Un seul Electron pour tous les programmes :** chaque programme tourne dans sa propre fenêtre au sein de la même application. Cela économise environ 250 Mo par programme par rapport à des applications de bureau séparées.
- **Application web :** [4inzooalgown.github.io/OpenSuite](https://4inzooalgown.github.io/OpenSuite/) fonctionne dans le navigateur et sur téléphone, s'installe (« Sur l'écran d'accueil ») et marche ensuite hors ligne.
- **Aussi dans le navigateur :** la bibliothèque et le convertisseur de fichiers tournent sans installation. Les quatre pages autonomes s'ouvrent dans un nouvel onglet ; le Lichtplaner a besoin pour l'instant de l'application de bureau.

## Les programmes

| Domaine | Programme | Ce qu'il fait |
|---|---|---|
| Fichiers | **Convertisseur de fichiers** | Images, audio/vidéo, documents, données, CAO (PDF/SVG → DXF), 3D ([détails](#convertisseur-de-fichiers-openconvert)) |
| Fichiers | **Modèles de dossiers** | Dossiers de projet à partir de son propre modèle, directement sur la clé |
| Fichiers | **Documents** | PDF : trier, faire pivoter, supprimer, fusionner et scinder des pages, page blanche, texte (Helvetica/Times/Courier, gras), note, stylo, surligneur, ligne, flèche, rectangle, ellipse, tampon, signature dessinée ou en image, numéros de page, filigrane, formulaires, zoom, annuler |
| Fichiers | **NAS et données** | Parcourir, envoyer et télécharger via WebDAV (de partout) ; connecter un lecteur réseau ; accès chiffrés |
| Fichiers | **Récupération de données** ([détails](#récupération-de-données-openrecover)) | Retrouver des fichiers supprimés sur disques durs, SSD, clés USB et images disque : NTFS, FAT12/16/32, exFAT, ext2/3/4 avec noms et dossiers, recherche approfondie de plus de 30 types de fichiers, partitions perdues, image disque avec carte des secteurs défectueux, récupération uniquement vers un autre disque, rapport avec SHA-256. Lecture seule, n'écrit jamais sur la source |
| Planifier et construire | **Lichtplaner** ([OPENLUX](https://github.com/4inzOoalGown/OPENLUX), projet à part) | Calcul d'éclairage avec DWG/DXF, LDT/IES, radiosité, UGR |
| Planifier et construire | **Calcul d'éclairage**, **planificateur d'éclairage** | pages de calcul autonomes |
| Planifier et construire | **Dessin** | CAO 2D : ligne, polyligne, rectangle, cercle, arc, texte, cotation, calques, accrochage, accrochage parallèle (même longueur, aligné), ortho, saisie des cotes, DXF/PDF/SVG |
| Planifier et construire | **Planificateur de chemins de câbles** | Chemins de câbles de point en point sur le plan (étage IFC, DXF/DWG, PDF ou image en fond, accrochage aux angles des murs), pièce d’angle ou coude à chaque angle, largeur/hauteur, contournements vers le bas ou le haut, vue 3D, liste de matériel avec accessoires, éclisses, suspentes, taux de remplissage, DXF/DWG |
| Planifier et construire | **Chantier** | Défauts et points ouverts par chantier avec photos (iPhone aussi), lieu, entreprise, échéance, état, en retard ; repère sur le plan ; liste PDF par entreprise, CSV, partage en ZIP |
| Planifier et construire | **Modèles IFC** | IFC2x3/IFC4 en 3D, étages, types d'éléments et calques IFC activables, masquer ou isoler des éléments, écarter les étages, rayons X, propriétés, coupe, mesure, quantités en CSV |
| Technique | **Calculs** | Ligne et protection selon NIBT 2020 (Ib ≤ In ≤ Iz, mode de pose, température, groupement, comparaison de toutes les sections), chute de tension (aussi en continu, avec réactance), court-circuit et coupure, puissance et compensation, RLC, remplissage de tubes/goulottes, courant moteur, chauffage, chauffe-eau, énergie, batterie, LED, chaque fois avec le détail du calcul |
| Technique | **KNX Studio** | Lire les projets ETS (.knxproj) et CSV, modifier les adresses de groupe et les exporter pour ETS, commander l’installation via une interface KNX IP (lumières, variateurs, stores, scènes, température), moniteur de groupe ; simulation sans installation |
| Technique | **Circuits** | Simuler des commandes dans un schéma électrique : boutons-poussoirs, contacteurs, auto-maintien, verrouillage, relais temporisés, disjoncteur-moteur, fins de course |
| Technique | **Analyse du PC** | Processeur, carte mère, RAM, carte graphique, SSD, charge par cœur, programmes par consommation, débit réseau/disques, NVIDIA en direct (température, charge, puissance, mémoire) ; en administrateur aussi la température des SSD, l'usure, les heures de fonctionnement et les erreurs |
| Technique | **Générateur de schémas** | page de planification autonome |
| Quotidien | **Codes QR** | avec image dans le code, logo, couleurs, Wi-Fi, contact, vérification de lisibilité |
| Quotidien | **Entraîneur d’examen** *(en cours de révision)* | Exercices adaptatifs (les thèmes faibles reviennent plus souvent), simulation d’examen chronométrée avec note, analyse des erreurs et progression ; la collection de questions est privée et non incluse |
| Quotidien | **Notes** | notes avec listes à cocher, épingler, couleurs, enregistrement en Markdown |
| Quotidien | **Check-lists de projet** | une liste par projet (modèles construction neuve/transformation/PV avec rapport de sécurité, avis d'installation …), fait/sans objet, échéances, notes, archives, PDF, dossier de projet à partir d'un modèle |
| Quotidien | **Photos de chantier** | trier et numéroter les photos par date de prise de vue (`{Projet}_{No}_{Date}`), renommer ou copier, date incrustée, réduire (EXIF conservé), annuler ; **rapport photo** en PDF (1, 2, 4 ou 6 photos par page, numéro, heure de prise de vue, remarque) ; photos iPhone (HEIC) |
| Quotidien | **Réseau** | trouver les appareils du réseau (IP, nom, fabricant, services ouverts), ping avec historique, tester des ports, Wake-on-LAN, traceroute, DNS |
| Quotidien | **Parole en texte** | dicter ou glisser un fichier audio/vidéo, hors ligne avec whisper.cpp, termes techniques, TXT/SRT, en note ; modèle plus précis téléchargeable ; **procès-verbal (IA)** : résumé, décisions, points en suspens et questions ouvertes avec un modèle de langage local |
| 3D | **Impression 3D** | formes de base, trous, modèles, glisser des STL/OBJ/3MF/STEP/IGES, export STL/3MF, « Imprimer » ouvre le trancheur (Bambu Studio, OrcaSlicer, PrusaSlicer, Cura) |
| 3D | **Numérisation 3D** | afficher des nuages de points et des scans (PLY, XYZ, PTS, LAS, OBJ, STL, GLB), mesurer, définir l'échelle, alléger ; **photos → 3D** : nuage de points ou maillage 3D dense texturé (COLMAP + OpenMVS ; avec NVIDIA, OpenMVS calcule sur la carte graphique) |
| 3D | **Support de circuit imprimé** | Support avec entretoises pour une carte : dimensions et trous (tableau ou double-clic, déplaçables), trou pilote ou traversant, logement d’écrou, coins arrondis, modèles (Raspberry Pi, Arduino), contrôle avec correction proposée, STL/3MF/OpenSCAD, trancheur |

## Télécharger

La version portable se trouve dans les **[Releases](https://github.com/4inzOoalGown/OpenSuite/releases/latest)** sous le nom `OpenSuite-Portable-<version>.zip`. Décompresser, copier le dossier `OpenSuite` sur une clé USB ou ailleurs, lancer `OpenSuite.exe`.

Ou sans rien télécharger : ouvrir l'**[application web](https://4inzooalgown.github.io/OpenSuite/)**.

## Nouveau dans la 0.9

- **Cinq nouveaux programmes :** planificateur de chemins de câbles, chantier (défauts et points ouverts), KNX Studio, support de circuit imprimé et entraîneur d’examen (en cours de révision, avec votre propre collection privée de questions).
- **Planificateur de chemins de câbles :** plan depuis IFC (coupe par étage, bâtiment en 3D), DXF/DWG, PDF ou image ; les points s’accrochent aux angles des murs. Pièce d’angle ou coude à chaque angle, contournements sous ou au-dessus des obstacles, coudes montants et descendants, tés, liste de matériel, taux de remplissage, DXF/DWG.
- **Décalquer des plans :** scans, photos de téléphone et PDF numérisés deviennent un DXF avec une ligne par trait (au lieu de deux contours) ; ombres et bruit sont compensés, échelle et dpi exacts.
- **Enregistrer en DWG** dans le convertisseur et le planificateur de chemins de câbles (application de bureau, GNU LibreDWG).
- **KNX Studio :** tunnel KNXnet/IP, recherche des interfaces, moniteur de groupe, commande par pièce, simulation ; lecture des projets ETS et CSV, export pour ETS.
- **Support de circuit imprimé :** repris d’un outil séparé et étendu (logement d’écrou, coins arrondis, modèles, 3MF, trancheur). STL vérifié : étanche, trous exacts, tranché dans Bambu Studio.

<details>
<summary><b>Nouveau dans la 0.8</b></summary>

- **Calculs intègre désormais la boîte à outils Elektroplaner :** ligne et protection selon NIBT 2020 (Ib ≤ In ≤ Iz, mode de pose, température ambiante, groupement, comparaison de toutes les sections), chute de tension (aussi en continu et en aluminium, avec réactance), court-circuit et coupure (section PE propre), puissance et compensation, RLC. Mêmes tables et formules que la boîte à outils, recalculées contre elle dans 16 cas : résultat et chaque étape identiques. La tuile séparée de la boîte à outils disparaît.
- **Nouveau design :** couleurs de boîtier comme dans une armoire électrique (RAL 7035 clair, RAL 7016 foncé), le cuivre réservé aux actions, les cinq domaines aux couleurs des conducteurs (fichiers brun, planifier et construire noir, technique gris, quotidien bleu, 3D vert-jaune). La bibliothèque présente le programme choisi comme une plaque signalétique, et en dessous les programmes sur un rail par domaine. Police Barlow / Barlow Semi Condensed (fournie).

</details>

<details>
<summary><b>Nouveau dans la 0.7</b></summary>

- **Photos iPhone (HEIC/HEIF)** dans le convertisseur (→ JPG/PNG/PDF, les données de l'appareil restent dans le JPG) et dans les photos de chantier (date de prise de vue, tampon, réduction). libheif en WebAssembly.
- **Rapport photo (PDF)** dans les photos de chantier : une remarque par photo dans la liste, sélection par case à cocher, titre, auteur, 1/2/4/6 photos par page. Enregistré dans le dossier des photos.
- **Dictée** directement dans les notes (au curseur) et les check-lists (nouveau point ou note sur un point), hors ligne avec whisper.cpp.
- **DWG** (AutoCAD) dans le convertisseur (→ PDF, DXF, SVG, PNG) et dans le programme de dessin. LibreDWG convertit le DWG en DXF, puis le même lecteur que pour le DXF prend le relais (calques, couleurs, blocs, textes). Les plans en mètres sont correctement cadrés.
- **Résumer une séance :** llama.cpp (Vulkan : NVIDIA, AMD, Intel ; sinon le processeur) avec Qwen3.5-4B (2,9 Go, téléchargé une fois). Procès-verbal avec résumé, sujets, décisions, points en suspens (cochables dans une note) et questions ouvertes. Les longues séances sont lues par morceaux. RTX 5090 : environ 8 s ; processeur (Ryzen 7 7800X3D) : environ 90 s.
- **Dessin : accrochage parallèle.** Une ligne presque parallèle à une ligne existante devient exactement parallèle et s'accroche à la même longueur ou alignée sur son début/sa fin (ligne d'aide en tirets, indication au curseur).
- **Application web** sur GitHub Pages, installable, hors ligne (le service worker enregistre toutes les parties des programmes sauf ffmpeg pour la vidéo, chargé au besoin), affichage pour téléphone.

</details>

## Convertisseur de fichiers (OpenConvert)

| De | Vers |
|---|---|
| Images : PNG, JPG, WEBP, GIF, BMP, ICO, TIFF, AVIF, SVG | PNG, JPG, WEBP, GIF, BMP, ICO (plusieurs tailles), TIFF, PDF ; **vectoriser** en SVG et DXF |
| Vidéo : MP4, MKV, WEBM, MOV, AVI, FLV, WMV, M4V, MPG, TS, 3GP | MP4 (H.264), WEBM, MKV, MOV, AVI, GIF animé, piste audio en MP3, WAV, OGG, FLAC, M4A, OPUS |
| Audio : MP3, WAV, OGG, FLAC, M4A, AAC, OPUS, WMA, AIFF, AMR | MP3, WAV, OGG, FLAC, M4A, OPUS, AAC |
| PDF | PNG/JPG (un fichier par page), texte, **DXF**, SVG, réenregistré ; **fusionner** plusieurs PDF et images **en un seul PDF** |
| PDF (numérisé aussi), scan ou photo d’un plan | **DXF en lignes** (une ligne par trait, surfaces pleines en contour, à l’échelle), dans l’application de bureau aussi **DWG** |
| Word (DOCX), Markdown, HTML, texte | PDF, HTML, Markdown, texte |
| Données : Excel (XLSX/XLS), Calc (ODS), CSV, TSV, JSON, YAML, XML, TOML | tous entre eux, plus tableau HTML et Markdown |
| CAO : DXF | SVG, PDF (cadré en A3), PNG, JPG |
| CAO : SVG | DXF (lignes, cercles, texte, transformations) |
| 3D : STL, OBJ, PLY, GLB, GLTF, 3MF | STL, OBJ, PLY, GLB |

Réglable : largeur/hauteur maximale, qualité d'image, qualité vidéo, débit audio, cadence du GIF, résolution PDF, séparateur CSV (par défaut `;` pour Excel en Suisse/Allemagne), échelle CAO, reprise du texte et des surfaces, couleurs lors de la vectorisation.

<details>
<summary><b>PDF → DXF</b></summary>

- Lit les vrais vecteurs d'un PDF issu de programmes de CAO et de dessin : lignes, polylignes, courbes (en polyligne fine), rectangles et textes avec hauteur et rotation. Les couleurs de trait deviennent des couleurs CAO.
- Unité : millimètres. Avec l'**échelle 1:x**, un plan est converti en cotes réelles (1:100 → une ligne de 70,6 mm devient 7056 mm).
- PDF de plusieurs pages → un DXF par page. Format DXF R12 (ASCII) ; s'ouvre dans AutoCAD, BricsCAD, LibreCAD, DraftSight, QCAD et dans le Lichtplaner.
- Les **scans** ne contiennent pas de lignes, seulement une image. Il faut alors passer d'abord par PDF → PNG, puis PNG → DXF (vectoriser). La vectorisation produit des contours (une ligne devient une surface étroite) et n'est pas plus précise que le scan.

</details>

<details>
<summary><b>Navigateur ou bureau</b></summary>

| | Navigateur | Application de bureau |
|---|---|---|
| Audio/vidéo | ffmpeg.wasm (chargé à la première vidéo, environ 30 Mo), plus lent, jusqu'à environ 1,8 Go | vrai ffmpeg, rapide, sans limite de taille |
| DOCX/Markdown/HTML → PDF | mise en page simple (titres, paragraphes, listes, tableaux en texte) | exacte, via l'impression de Chromium |
| Enregistrer | téléchargement, plusieurs fichiers en ZIP | directement dans un dossier (au choix dans les réglages), rien n'est écrasé |

</details>

## En détail

<details>
<summary><b>Modèles de dossiers</b></summary>

Écrire l'arborescence sous forme de texte indenté (une ligne par dossier, indentation = sous-dossier, `a/b` fonctionne aussi), avec les champs `{Nr}`, `{Name}`, `{Kunde}`, `{Jahr}`, `{Datum}` (numéro, nom, client, année, date). Saisir le numéro et le nom du projet, puis **créer les dossiers**. Dans la version portable, le dossier est créé à côté du dossier `OpenSuite`, donc sur la clé directement à la racine du lecteur, et peut ensuite être glissé sur le PC. Les dossiers existants sont seulement complétés, rien n'est écrasé. Les noms invalides sous Windows (`CON`, `:` etc.) sont neutralisés, et `../` ne peut pas sortir du dossier cible. Dans le navigateur : choisir un dossier (Chrome, Edge) ou obtenir un ZIP.

</details>

<details>
<summary><b>Codes QR</b></summary>

Contenus : lien, texte, Wi-Fi, contact (vCard), e-mail, téléphone. Mise en forme : carrés, points arrondis ou ronds, coins droits, arrondis ou ronds, couleurs au choix, fond transparent, marge. **Image dans le code :** l'image remplit le code, les modules de données se posent dessus en petits points, et les motifs de repérage restent pleins (correction d'erreurs réglée automatiquement sur H). Logo au centre. Enregistrement en PNG (1024 ou 2048 px) ou SVG, copie dans le presse-papiers. Le mot de passe Wi-Fi n'est jamais enregistré.

L'application relit elle-même chaque code (jsQR, dans deux résolutions proches d'un téléphone) et affiche « bien lisible », « limite » ou « illisible ». Vérifié : classique, arrondi, image dans le code (taille des points de 30 à 60 %) et logo jusqu'à 30 % bien lisibles ; un code peu contrasté est correctement reconnu comme illisible. Des points ronds sur des liens très longs donnent « limite ». Tester quand même avec un téléphone avant d'imprimer.

</details>

<details id="récupération-de-données-openrecover">
<summary><b>Récupération de données (OpenRecover)</b></summary>

**Source :** dans l'application de bureau, tous les disques durs, SSD, clés USB et cartes mémoire avec leurs partitions, lettres de lecteur, SSD/HDD, bus et disque système ; en plus les images disque brutes (`.img`, `.dd`, `.raw`). Dans le navigateur uniquement des images, car le navigateur ne peut pas lire les disques.

**Lecture seule :** chaque source est ouverte avec `O_RDONLY`, il n'existe aucune commande d'écriture pour les sources, rien n'est formaté, réparé ni modifié dans les partitions. Un secteur d'amorçage détruit n'est remplacé par sa copie de secours qu'à la lecture. Sous Windows, Linux et macOS, lire des disques exige des droits d'administrateur : sur demande, OpenRecover lance un petit assistant (`electron/recover-helper.cjs`) avec ces droits, qui peut seulement ouvrir et lire des disques ; le reste de l'application tourne sans droits d'administrateur. L'assistant se connecte via `127.0.0.1` avec une clé à usage unique et se ferme avec l'application. Il est lancé via l'invite UAC sous Windows, via `pkexec` sous Linux et via la demande de mot de passe du système (`osascript`) sous macOS. Si macOS refuse encore la lecture, OpenSuite a besoin de l'accès complet au disque.

**Recherche rapide :** lit le système de fichiers lui-même : NTFS (MFT avec fixups, data runs, enregistrements d'extension, fichiers orphelins, $MFTMirr en secours), FAT12/16/32 (noms longs, dossiers supprimés, premier caractère perdu retrouvé grâce à la somme de contrôle LFN), exFAT (groupes d'entrées avec somme de contrôle, NoFatChain, fuseau horaire), ext2/3/4 (extents et listes de blocs, entrées supprimées dans l'espace libre des répertoires, anciennes copies d'inodes et de répertoires dans le journal). Les fichiers FAT/exFAT supprimés sans chaîne de clusters sont supposés contigus en sautant les clusters occupés, comme le fait The Sleuth Kit ; ils sont marqués ≈ « emplacement estimé ».

**Recherche approfondie :** examine chaque secteur de 512 octets à la recherche d'en-têtes de fichiers (JPEG, PNG, GIF, BMP, WebP, HEIC, MP4/MOV, MKV/WebM, AVI, WAV, MP3, Ogg, PDF, ZIP, DOCX/XLSX/PPTX, ODT/ODS/ODP, EPUB, DOC/XLS/PPT, RTF, 7z, TAR, SQLite) et vérifie la structure complète de chaque trouvaille. En option, uniquement dans l'espace libre d'une partition. Elle peut être mise en pause et reprise ; l'avancement est enregistré toutes les 20 s et à la fin (`Daten/OpenRecover/Sitzungen`). Elle collecte aussi les secteurs d'amorçage et superblocs des partitions perdues.

**État de chaque fichier :** *intact* (structure entièrement vérifiée), *partiel* (tronqué, trou, écrasé), *endommagé* (le contenu ne correspond pas), *non vérifié* (pas de contrôle pour ce type). Aucune probabilité de récupération n'est estimée. Des avertissements couvrent les SSD (TRIM : les blocs supprimés se lisent comme des zéros), le disque système, les supports amovibles (refuser le formatage ou la réparation), BitLocker/LUKS, les secteurs illisibles et les alertes SMART.

**Récupérer** uniquement vers un autre disque physique : destination et source sont comparées par numéro de disque et numéro de série, l'espace libre est vérifié avant, les fichiers existants ne sont jamais écrasés. Chaque fichier est haché à l'écriture, puis relu et comparé sur la destination. Rapport en HTML, CSV et JSON avec SHA-256, origine et remarques. Si la destination est pleine, la récupération s'arrête, le fichier à moitié écrit est supprimé et tout ce qui a déjà été récupéré reste. **Créer une image** lit le disque une fois, remplit de zéros les secteurs illisibles et enregistre à côté une carte des erreurs avec SHA-256.

Limites : pas de RAID/LVM/Storage Spaces, pas de systèmes de fichiers APFS/HFS+/ReFS (la recherche approfondie fonctionne), disques chiffrés seulement déverrouillés ; les disques en panne mécanique relèvent d'un laboratoire. Le SSD interne des Mac avec puce Apple ou puce T2 est toujours chiffré par le matériel ; une analyse brute n'y trouve pratiquement rien ; les disques externes ne sont pas concernés. La recherche approfondie ne trouve les fichiers fragmentés sans entrées du système de fichiers que jusqu'au premier trou.

</details>

<details>
<summary><b>Les pages autonomes</b></summary>

Le calcul d'éclairage, le planificateur d'éclairage et le générateur de schémas sont chacun un fichier HTML (l'ancienne boîte à outils Elektroplaner se trouve dans « Calculs » depuis la 0.8). `npm run sync:tools` les récupère dans le dossier du Lichtplaner (ou `TOOLS_DIR`) vers `public/tools/<id>/` et remplace au passage Google Fonts par des polices fournies (Barlow, SIL Open Font License) ; elles fonctionnent ainsi hors ligne depuis la clé USB. Elles enregistrent leurs saisies comme avant dans le stockage du navigateur, donc dans `Daten` pour la version portable.

</details>

<details>
<summary><b>Clé USB : configuration, démarrage automatique, sauvegarde</b></summary>

- **Préparer la clé** (réglages) : nom de lecteur et icône d'OpenSuite, `OpenSuite starten.cmd` à la racine de la clé.
- **Démarrage automatique sur ce PC :** pour des raisons de sécurité, Windows ne lance rien tout seul depuis une clé USB (`autorun.inf` ne définit que le nom et l'icône). Un petit surveillant tourne donc sur votre propre PC, sans droits d'administrateur (`%LOCALAPPDATA%\OpenSuite-Autostart`, entrée « OpenSuite USB » dans les applications de démarrage). Il n'ouvre OpenSuite que pour les clés dont le numéro de série est enregistré. Le désactiver le supprime.
- **Exécuter en administrateur ?** Au démarrage, OpenSuite le demande discrètement en haut à droite. « Oui » le relance avec la confirmation de Windows (UAC). Désactivable.
- **Sauvegarder les données :** réglages, bibliothèque du Lichtplaner et, si on le souhaite, les scans 3D dans un ZIP. « NAS et données » le dépose sur le NAS (dossier `OpenSuite-Sicherungen`, les 5 dernières) et restaure la plus récente sur une nouvelle clé.

</details>

<details>
<summary><b>Mises à jour</b></summary>

Au démarrage, OpenSuite demande aux GitHub Releases quelle est la dernière version (uniquement le numéro de version ; sans internet, rien ne se passe). S'il y en a une plus récente, « Mise à jour disponible » apparaît en bas à droite avec **Mettre à jour maintenant**, **Plus tard** et **Ignorer**. La mise à jour télécharge `OpenSuite-Portable-<version>.zip`, la décompresse dans le dossier Temp, ferme OpenSuite et lance un petit script PowerShell (`electron/update.cjs`). Celui-ci attend la fermeture d'OpenSuite, copie les nouveaux fichiers (`resources` et `locales` en miroir, `Daten` intact) et relance OpenSuite. En cas d'erreur, l'ancienne version reste utilisable et le journal se trouve dans `Daten/Update-Fehler.log`. Si le dossier du programme est protégé en écriture, OpenSuite propose la page de téléchargement. Désactivable sous Réglages → Mises à jour. Pour les tests, `OS_UPDATE_URL` redirige la source.

Pour que cela fonctionne, chaque release doit contenir le ZIP sous le nom `OpenSuite-Portable-<version>.zip` et l'étiquette doit s'appeler `v<version>` (exactement comme `npm run dist` les produit).

</details>

<details>
<summary><b>Portable</b></summary>

- Au démarrage, l'application empaquetée crée `Daten` à côté d'`OpenSuite.exe` et y écrit tout (y compris le stockage du navigateur et les caches). Rien ne va dans `%APPDATA%`.
- Si le support est protégé en écriture, elle utilise le dossier normal des données de programme.
- `OpenSuite.exe --report` indique où elle écrit et quels programmes sont inclus.

Après `npm run build`, la version navigateur du dossier `dist/` peut être servie par n'importe quel serveur web simple (un NAS, par exemple).

</details>

## Vérifié

- **Dans le navigateur :** chaque fichier de test vers chaque format proposé, 168 vérifications, toutes réussies.
- **Application de bureau** avec `npm test` : 49 vérifications, toutes réussies.
- **Récupération de données** avec `npm run test:recover` : 170 vérifications sur des images créées sous Linux avec les vrais pilotes (NTFS via ntfs-3g, exFAT, FAT32, ext4 via le noyau, GPT, MBR, table de partitions effacée). Chaque fichier de test supprimé est retrouvé et, une fois récupéré, identique bit à bit (SHA-256) à l'original, y compris un fichier fragmenté en trois morceaux. En plus : fichiers tronqués, écrasés et endommagés bien classés, aucune trouvaille inventée dans des données aléatoires, recherche approfondie interrompue puis reprise identique à une recherche continue, enregistrements MFT et secteur d'amorçage détruits, erreurs de lecture, destination pleine, destination sur le même disque refusée, source inchangée, liste des disques et attribution des disques sous Linux, Windows et macOS (APFS) à partir de sorties système simulées. Rien n'est jamais écrit sur de vrais disques.
- **Version portable**, copiée dans un autre dossier et lancée depuis là : tous les programmes, COLMAP et ffmpeg fonctionnent, les données vont dans `Daten`, les 13 vérifications du lanceur réussissent.

<details>
<summary><b>Ce qui est vérifié exactement</b></summary>

Dans le navigateur avec `(await import('/tests/selftest.ts')).run({ media: true })` dans la console du serveur de développement, entre autres :

| Vérification | Résultat |
|---|---|
| PDF → DXF : ligne 100/100 → 300/100 pt | 35,278/35,278 → 105,833/35,278 mm (exact) |
| PDF → DXF : cercle r = 50 pt | 17,644 mm (attendu 17,639) |
| PDF → DXF à l'échelle 1:100 | 7055,6 mm |
| Lecture DXF : bloc inséré avec rotation (90°) | exact |
| Lecture DXF : arc avec bulge, MTEXT avec saut de ligne et tréma, %%c → Ø | correct |
| SVG → DXF : cercle, rectangle, groupe pivoté, tréma | à 0,005 mm près |
| CSV avec `;`, virgule décimale, guillemets, trémas → JSON | correct |
| JSON → XLSX → JSON | mêmes données |
| Fusion PDF + image | 3 pages |
| OBJ (6 quadrilatères) → STL | 12 triangles |

L'application de bureau vérifie avec `npm test` : ffmpeg, DOCX/Markdown → PDF, enregistrement sans écrasement, le lanceur, le Lichtplaner (lecteur DWG, processus de calcul), chaque programme dans sa propre fenêtre, les modèles de dossiers, le NAS via WebDAV contre un serveur de test local (dossiers, envoi avec tréma, renommage, téléchargement, suppression, mauvais mot de passe). Depuis la 0.6 aussi : parole en texte (une dictée produite avec la synthèse vocale de Windows, 5 mots de contrôle sur 5), ping vers le routeur, numéroter des photos et annuler, créer et restaurer une sauvegarde, toutes les nouvelles fenêtres. Avec `OS_SELFTEST_SCAN=1`, en plus, photos → 3D : 36 photos rendues, toutes utilisées, environ 8800 points en 28 s.

Recalculé à la main : volume d'impression 3D d'une boîte avec couvercle exact (41 900,8 mm³), cube STEP fermé ; tous les calculateurs électriques contre un calcul manuel ; commandes (auto-maintien, disjoncteur-moteur, inversion de sens avec verrouillage par boutons, étoile-triangle après 5 s, minuterie d'escalier après 10 s, circuit oscillant détecté) ; accrochage CAO 2D (extrémité, milieu, intersection), saisie des cotes, aller-retour DXF ; PDF avec formulaire, page pivotée et annotations ; maison IFC avec étages et propriétés ; coffre-fort (mauvais mot de passe maître refusé).

Régénérer les fichiers de test : `npm run fixtures` (nécessite Python avec Pillow).

</details>

## Pas encore

- DXF → DXF dans une autre version
- Photos RAW, PowerPoint, ODT
- PDF → Word
- La vectorisation d'images est prévue pour des dessins au trait, pas pour des photos
- Photos → 3D : la version CUDA d'OpenMVS embarque CUDA et ne demande que le pilote NVIDIA habituel (sans installation ni droits d'administrateur). Les PC sans NVIDIA calculent sur le processeur. COLMAP CUDA n'est pas inclus : lors du test (RTX 5090), il était plus lent qu'OpenMVS pour les cartes de profondeur
- Analyse du PC : sans droits d'administrateur, Windows ne fournit ni les températures ni la charge graphique
- Parole en texte : le suisse allemand est écrit en allemand standard, le dialecte ne fonctionne qu'en partie ; le petit modèle se trompe plus souvent que le modèle précis téléchargeable
- Démarrage automatique uniquement sur les PC où il a été activé une fois
- Procès-verbal IA : le petit modèle (4 milliards de paramètres, pour tenir sur une clé FAT32) confond parfois des personnes ou des dates. Toujours vérifier le résultat
- Écrire du DWG (lecture seulement) ; le test DWG demande un fichier à soi (`OS_DWG=…`), les plans de tiers ne font pas partie du projet
- Le Lichtplaner dans le navigateur (il faut remplacer ouvrir/enregistrer/bibliothèque sans bureau)
- Ouvrir des fichiers `.lpj` dans la suite par double-clic (fonctionne toujours avec le Lichtplaner autonome)
- Récupération de données : accès aux disques sous Windows et macOS testé jusqu'ici uniquement avec des sorties système simulées, pas sur de vrais appareils ; pas de lecteurs RAID, LVM ni APFS/HFS+/ReFS ; recréer les images de test demande Linux avec root (`tests/recover/make-images.sh`)

## Compiler soi-même

```
npm install
# Photos → 3D : COLMAP 4.2.1 (sans CUDA) depuis github.com/colmap/colmap dans vendor/colmap-x,
# OpenMVS 2.4.0 depuis github.com/cdcseacave/openMVS : Windows_x64 dans vendor/openmvs, Windows_x64_CUDA dans vendor/openmvs-cuda
npm run sync:lux   # compiler le Lichtplaner et le récupérer dans programs/lux (cherche ../Lichtplaner ou Desktop\Lichtplaner, sinon LUX_DIR)
npm run sync:tools # récupérer calcul d'éclairage, planificateur d'éclairage et générateur de schémas dans public/tools
npm run dev        # version navigateur : http://localhost:5173
npm run app        # application de bureau (lanceur)
npm run dist       # version portable : release/OpenSuite/ et release/OpenSuite-Portable-<version>.zip
npm test           # autotest de l'application de bureau (fenêtres invisibles)
npm run test:recover # récupération de données sur images de test (Node, sans disques)
```

L'application web est recompilée automatiquement à chaque push sur `main` (`.github/workflows/pages.yml`).

<details>
<summary><b>Comment le Lichtplaner est intégré</b></summary>

Le Lichtplaner reste un projet à part avec son propre suivi de versions. `npm run sync:lux` le compile et copie l'application terminée, ses fonctions de bureau (`electron/ipc.cjs`, `electron/preload.cjs`) et l'icône dans `programs/lux/`. OpenSuite le lance de là dans sa propre fenêtre (`app://lux/`). Les fonctions de bureau (ouvrir, enregistrer, rapport, bibliothèque de luminaires, surveillance des téléchargements) sont le même code que dans le Lichtplaner lui-même. Dans la suite, la bibliothèque de luminaires se trouve sous `Daten/Lichtplaner/`.

Après une modification du Lichtplaner : `npm run sync:lux`, puis `npm run dist`.

</details>

### Structure

```
src/suite/        lanceur (bibliothèque), design (clair/foncé), réglages, liste des programmes, aiguillage navigateur/bureau
src/modules/      un dossier par programme intégré
  convert/engine/ image, media, docs, data, cad, model3d
  recover/engine/ récupération de données : partitions, NTFS, FAT, exFAT, ext4, signatures (dans un web worker)
programs/lux/     Lichtplaner fourni (issu de npm run sync:lux, pas dans git)
electron/         lanceur et fenêtres de programme, dossier de données portable, ffmpeg, enregistrement, HTML → PDF
scripts/          sync-lux (récupérer le Lichtplaner), make-portable (dossier USB et ZIP)
```

Un nouveau programme : créer un dossier sous `src/modules/` et l'inscrire dans `src/suite/modules.tsx` (nom, icône, couleur de la vignette, fonctions). Un programme autonome comme le Lichtplaner va dans `programs/<id>/` et s'inscrit sous `PROGRAMS` dans `electron/main.cjs`.

## Licence

GPL-3.0-or-later.
