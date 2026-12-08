<div align="center">

<sub>[English](README.en.md) · [Deutsch](README.md) · **Español** · [Français](README.fr.md)</sub>

<img src="build/icon.png" alt="" width="96">

# OpenSuite

**26 herramientas de planificación, archivos, técnica y 3D en un solo lanzador. Desde un USB, sin instalación.**

[![Versión](https://img.shields.io/github/v/release/4inzOoalGown/OpenSuite?style=flat-square&color=c8834f&label=versi%C3%B3n)](https://github.com/4inzOoalGown/OpenSuite/releases/latest)
[![Aplicación web](https://img.shields.io/badge/aplicaci%C3%B3n%20web-abrir%20en%20el%20navegador-c8834f?style=flat-square)](https://4inzooalgown.github.io/OpenSuite/)
[![Windows portátil](https://img.shields.io/badge/Windows-port%C3%A1til-0078D6?style=flat-square)](#descarga)
[![Licencia: GPL-3.0-or-later](https://img.shields.io/badge/licencia-GPL--3.0--or--later-lightgrey?style=flat-square)](#licencia)

<a href="https://4inzooalgown.github.io/OpenSuite/"><img src="docs/screenshot.png" alt="La biblioteca de OpenSuite: el conversor de archivos como placa de características y, debajo, los programas por área" width="860"></a>

</div>

OpenSuite funciona como un lanzador de juegos: abres la biblioteca, eliges un programa, pulsas **Iniciar** y se abre en su propia ventana. Todos los programas comparten diseño y ajustes.

> La aplicación está en alemán, y varias herramientas siguen normas suizas (NIN).

- **Portátil:** copia la carpeta `OpenSuite` a un USB e inicia `OpenSuite.exe`. Sin instalación; todos los datos (ajustes, biblioteca de luminarias) quedan en la carpeta `Daten` de al lado.
- **Un solo Electron para todos los programas:** cada programa se abre como ventana propia dentro de la misma aplicación. Eso ahorra unos 250 MB por programa frente a aplicaciones de escritorio separadas.
- **Aplicación web:** [4inzooalgown.github.io/OpenSuite](https://4inzooalgown.github.io/OpenSuite/) funciona en el navegador y en el móvil, se puede instalar («Añadir a pantalla de inicio») y después funciona sin conexión.
- **También en el navegador:** la biblioteca y el conversor de archivos funcionan sin instalar nada. Las cuatro páginas independientes se abren en una pestaña nueva; el Lichtplaner necesita por ahora la aplicación de escritorio.

## Los programas

| Área | Programa | Qué hace |
|---|---|---|
| Archivos | **Conversor de archivos** | Imágenes, audio/vídeo, documentos, datos, CAD (PDF/SVG → DXF), 3D ([detalles](#conversor-de-archivos-openconvert)) |
| Archivos | **Plantillas de carpetas** | Carpetas de proyecto a partir de una plantilla propia, directamente en el USB |
| Archivos | **Documentos** | PDF: ordenar, girar, borrar, unir y dividir páginas, página en blanco, texto (Helvetica/Times/Courier, negrita), nota, lápiz, resaltador, línea, flecha, rectángulo, elipse, sello, firma dibujada o como imagen, números de página, marca de agua, formularios, zoom, deshacer |
| Archivos | **NAS y datos** | Explorar, subir y descargar por WebDAV (desde cualquier lugar); conectar una unidad de red; credenciales cifradas |
| Archivos | **Recuperación de datos** ([detalles](#recuperación-de-datos-openrecover)) | Encontrar archivos borrados en discos duros, SSD, memorias USB e imágenes de disco: NTFS, FAT12/16/32, exFAT, ext2/3/4 con nombres y carpetas, búsqueda profunda de más de 30 tipos de archivo, particiones perdidas, imagen de disco con mapa de sectores defectuosos, recuperación solo a otra unidad, informe con SHA-256. Solo lee, nunca escribe en el origen |
| Planificar y construir | **Lichtplaner** ([OPENLUX](https://github.com/4inzOoalGown/OPENLUX), proyecto propio) | Cálculo de iluminación con DWG/DXF, LDT/IES, radiosidad, UGR |
| Planificar y construir | **Cálculo de iluminación**, **planificador de alumbrado** | páginas de cálculo independientes |
| Planificar y construir | **Dibujo** | CAD 2D: línea, polilínea, rectángulo, círculo, arco, texto, cotas, capas, referencias, referencia paralela (misma longitud, alineada), orto, medidas tecleadas, DXF/PDF/SVG |
| Planificar y construir | **Planificador de bandejas** | Bandejas de cables de punto a punto sobre el plano (planta IFC, DXF/DWG, PDF o imagen de fondo, captura en esquinas de muros), pieza de esquina o curva en cada esquina, ancho/alto, desvíos hacia abajo o arriba, vista 3D, lista de material con accesorios, uniones, soportes, grado de ocupación, DXF/DWG |
| Planificar y construir | **Obra** | Defectos y pendientes por obra con fotos (también iPhone), lugar, empresa, plazo, estado, vencidos; marca en el plano; lista PDF por empresa, CSV, compartir como ZIP |
| Planificar y construir | **Modelos IFC** | IFC2x3/IFC4 en 3D, plantas, tipos de elemento y capas IFC activables, ocultar o aislar elementos sueltos, separar plantas, rayos X, propiedades, sección, medición, cantidades en CSV |
| Técnica | **Cálculos** | Línea y protección según NIN 2020 (Ib ≤ In ≤ Iz, método de instalación, temperatura, agrupamiento, comparación de todas las secciones), caída de tensión (también en continua, con reactancia), cortocircuito y desconexión, potencia y compensación, RLC, ocupación de tubos/canales, corriente de motor, calefacción, termo, energía, batería, LED, siempre con el desarrollo del cálculo |
| Técnica | **KNX Studio** | Leer proyectos ETS (.knxproj) y CSV, editar direcciones de grupo y exportarlas para ETS, manejar la instalación por una interfaz KNX IP (luces, reguladores, persianas, escenas, temperatura), monitor de grupo; simulación sin instalación |
| Técnica | **Circuitos** | Simular mandos en un esquema eléctrico: pulsadores, contactores, autorretención, enclavamiento, relés temporizados, guardamotor, finales de carrera |
| Técnica | **Análisis del PC** | Procesador, placa base, RAM, gráfica, SSD, carga por núcleo, programas por consumo, velocidad de red/unidades, NVIDIA en directo (temperatura, carga, potencia, memoria); como administrador también temperatura de los SSD, desgaste, horas de uso y errores |
| Técnica | **Generador de esquemas** | página de planificación independiente |
| Día a día | **Códigos QR** | con imagen en el código, logotipo, colores, wifi, contacto, comprobación de legibilidad |
| Día a día | **Entrenador de exámenes** *(en revisión)* | Práctica adaptativa (los temas débiles salen más), simulación de examen con tiempo y nota, análisis de errores y progreso; la colección de preguntas es privada y no se incluye |
| Día a día | **Notas** | notas con listas de tareas, fijar, colores, guardar como Markdown |
| Día a día | **Listas de control de proyecto** | una lista por proyecto (plantillas de obra nueva/reforma/fotovoltaica con certificado de seguridad, aviso de instalación …), hecho/no aplica, plazos, notas, archivo, PDF, carpeta de proyecto a partir de una plantilla |
| Día a día | **Fotos de obra** | ordenar y numerar fotos por fecha de captura (`{Proyecto}_{Nº}_{Fecha}`), renombrar o copiar, fecha sobre la imagen, reducir (se conserva el EXIF), deshacer; **informe fotográfico** en PDF (1, 2, 4 o 6 fotos por página, número, hora de captura, observación); fotos de iPhone (HEIC) |
| Día a día | **Red** | encontrar dispositivos en la red (IP, nombre, fabricante, servicios abiertos), ping con historial, comprobar puertos, Wake-on-LAN, traceroute, DNS |
| Día a día | **Voz a texto** | dictar o arrastrar audio/vídeo, sin conexión con whisper.cpp, términos técnicos, TXT/SRT, como nota; modelo más preciso descargable; **acta (IA)**: resumen, acuerdos, tareas pendientes y preguntas abiertas con un modelo de lenguaje local |
| 3D | **Impresión 3D** | formas básicas, agujeros, plantillas, arrastrar STL/OBJ/3MF/STEP/IGES, exportar STL/3MF, «Imprimir» abre el laminador (Bambu Studio, OrcaSlicer, PrusaSlicer, Cura) |
| 3D | **Escaneo 3D** | ver nubes de puntos y escaneos (PLY, XYZ, PTS, LAS, OBJ, STL, GLB), medir, fijar la escala, aligerar; **fotos → 3D**: nube de puntos o malla 3D densa con textura (COLMAP + OpenMVS; con NVIDIA, OpenMVS calcula en la tarjeta gráfica) |
| 3D | **Soporte de placas** | Soporte con separadores para una placa: medidas y agujeros (tabla o doble clic, arrastrables), agujero piloto o pasante, alojamiento de tuerca, esquinas redondeadas, plantillas (Raspberry Pi, Arduino), comprobación con propuesta de corrección, STL/3MF/OpenSCAD, laminador |

## Descarga

En **[Releases](https://github.com/4inzOoalGown/OpenSuite/releases/latest)** está la versión portátil como `OpenSuite-Portable-<versión>.zip`. Descomprímela, copia la carpeta `OpenSuite` a un USB o a cualquier otro sitio e inicia `OpenSuite.exe`.

O sin descargar nada: abre la **[aplicación web](https://4inzooalgown.github.io/OpenSuite/)**.

## Novedades de la 0.9

- **Cinco programas nuevos:** planificador de bandejas, obra (defectos y pendientes), KNX Studio, soporte de placas y entrenador de exámenes (en revisión, con tu propia colección privada de preguntas).
- **Planificador de bandejas:** plano desde IFC (corte por planta, edificio en 3D), DXF/DWG, PDF o imagen; los puntos se ajustan a las esquinas de los muros. Pieza de esquina o curva en cada esquina, desvíos bajo o sobre obstáculos, curvas ascendentes y descendentes, piezas en T, lista de material, grado de ocupación, DXF/DWG.
- **Calcar planos:** escaneos, fotos del móvil y PDF escaneados se convierten en DXF con una línea por trazo (en lugar de dos contornos); se compensan sombras y ruido, escala y dpi correctos.
- **Guardar como DWG** en el conversor de archivos y en el planificador de bandejas (aplicación de escritorio, GNU LibreDWG).
- **KNX Studio:** túnel KNXnet/IP, búsqueda de interfaces, monitor de grupo, manejo por estancia, simulación; leer proyectos ETS y CSV, exportar para ETS.
- **Soporte de placas:** adoptado de una herramienta propia y ampliado (alojamiento de tuerca, esquinas redondeadas, plantillas, 3MF, laminador). STL comprobado: estanco, agujeros exactos, laminado en Bambu Studio.

<details>
<summary><b>Novedades de la 0.8</b></summary>

- **Cálculos incluye ahora la caja de herramientas Elektroplaner:** línea y protección según NIN 2020 (Ib ≤ In ≤ Iz, método de instalación, temperatura ambiente, agrupamiento, comparación de todas las secciones), caída de tensión (también en continua y en aluminio, con reactancia), cortocircuito y desconexión (sección de PE propia), potencia y compensación, RLC. Las mismas tablas y fórmulas que la caja de herramientas, comprobadas frente a ella en 16 casos: resultado y cada paso idénticos. Desaparece el mosaico propio de la caja de herramientas.
- **Nuevo diseño:** colores de envolvente como en un cuadro eléctrico (RAL 7035 claro, RAL 7016 oscuro), cobre solo para las acciones y las cinco áreas en los colores de los conductores (archivos marrón, planificar y construir negro, técnica gris, día a día azul, 3D verde-amarillo). La biblioteca muestra el programa elegido como placa de características y debajo los programas en un carril por área. Tipografía Barlow / Barlow Semi Condensed (incluida).

</details>

<details>
<summary><b>Novedades de la 0.7</b></summary>

- **Fotos de iPhone (HEIC/HEIF)** en el conversor (→ JPG/PNG/PDF, los datos de la cámara se conservan en el JPG) y en las fotos de obra (fecha de captura, sellado, reducción). libheif en WebAssembly.
- **Informe fotográfico (PDF)** en las fotos de obra: una observación por foto en la lista, selección con casillas, título, autor, 1/2/4/6 fotos por página. Se guarda en la carpeta de las fotos.
- **Dictado** directamente en las notas (en el cursor) y en las listas de control (punto nuevo o nota sobre un punto), sin conexión con whisper.cpp.
- **DWG** (AutoCAD) en el conversor (→ PDF, DXF, SVG, PNG) y en el programa de dibujo. LibreDWG convierte el DWG en DXF y después lo lee el mismo lector que para DXF (capas, colores, bloques, textos). Los planos en metros se ajustan correctamente.
- **Resumir una reunión:** llama.cpp (Vulkan: NVIDIA, AMD, Intel; si no, el procesador) con Qwen3.5-4B (2,9 GB, se descarga una vez). Acta con resumen, temas, acuerdos, tareas pendientes (marcables como nota) y preguntas abiertas. Las reuniones largas se leen por partes. RTX 5090: unos 8 s; procesador (Ryzen 7 7800X3D): unos 90 s.
- **Dibujo: referencia paralela.** Una línea casi paralela a otra existente pasa a ser exactamente paralela y se ajusta a la misma longitud o alineada con su inicio/final (línea auxiliar discontinua, indicación junto al cursor).
- **Aplicación web** en GitHub Pages, instalable, sin conexión (el service worker guarda todas las partes de los programas salvo ffmpeg para vídeo, que se carga cuando hace falta), vista para móvil.

</details>

## Conversor de archivos (OpenConvert)

| De | A |
|---|---|
| Imágenes: PNG, JPG, WEBP, GIF, BMP, ICO, TIFF, AVIF, SVG | PNG, JPG, WEBP, GIF, BMP, ICO (varios tamaños), TIFF, PDF; **vectorizar** a SVG y DXF |
| Vídeo: MP4, MKV, WEBM, MOV, AVI, FLV, WMV, M4V, MPG, TS, 3GP | MP4 (H.264), WEBM, MKV, MOV, AVI, GIF animado, pista de audio como MP3, WAV, OGG, FLAC, M4A, OPUS |
| Audio: MP3, WAV, OGG, FLAC, M4A, AAC, OPUS, WMA, AIFF, AMR | MP3, WAV, OGG, FLAC, M4A, OPUS, AAC |
| PDF | PNG/JPG (un archivo por página), texto, **DXF**, SVG, guardado de nuevo; **unir** varios PDF e imágenes **en un solo PDF** |
| PDF (también escaneado), escaneo o foto de un plano | **DXF como líneas** (una línea por trazo, superficies rellenas como contorno, a escala), en la aplicación de escritorio también **DWG** |
| Word (DOCX), Markdown, HTML, texto | PDF, HTML, Markdown, texto |
| Datos: Excel (XLSX/XLS), Calc (ODS), CSV, TSV, JSON, YAML, XML, TOML | todos entre sí, además de tabla HTML y Markdown |
| CAD: DXF | SVG, PDF (ajustado a A3), PNG, JPG |
| CAD: SVG | DXF (líneas, círculos, texto, transformaciones) |
| 3D: STL, OBJ, PLY, GLB, GLTF, 3MF | STL, OBJ, PLY, GLB |

Ajustable: anchura/altura máxima, calidad de imagen, calidad de vídeo, tasa de bits de audio, fotogramas por segundo del GIF, resolución del PDF, separador CSV (por defecto `;` para Excel en Suiza/Alemania), escala CAD, conservar texto y rellenos, colores al vectorizar.

<details>
<summary><b>PDF → DXF</b></summary>

- Lee los vectores reales de un PDF creado con programas de CAD y dibujo: líneas, polilíneas, curvas (como polilínea fina), rectángulos y textos con altura y giro. Los colores de línea pasan a colores CAD.
- Unidad: milímetros. Con **escala 1:x**, un plano se convierte a medidas reales (1:100 → una línea de 70,6 mm pasa a 7056 mm).
- PDF de varias páginas → un DXF por página. Formato DXF R12 (ASCII); se abre en AutoCAD, BricsCAD, LibreCAD, DraftSight, QCAD y en el Lichtplaner.
- Los **escaneos** no contienen líneas, solo una imagen. En ese caso, primero PDF → PNG y después PNG → DXF (vectorizar). La vectorización genera contornos (una línea se convierte en una superficie estrecha) y solo es tan precisa como el escaneo.

</details>

<details>
<summary><b>Navegador o escritorio</b></summary>

| | Navegador | Aplicación de escritorio |
|---|---|---|
| Audio/vídeo | ffmpeg.wasm (se carga con el primer vídeo, unos 30 MB), más lento, hasta unos 1,8 GB | ffmpeg real, rápido, sin límite de tamaño |
| DOCX/Markdown/HTML → PDF | maquetación sencilla (títulos, párrafos, listas, tablas como texto) | exacta, mediante la impresión de Chromium |
| Guardar | descarga, varios archivos como ZIP | directamente en una carpeta (elegible en los ajustes), no se sobrescribe nada |

</details>

## En detalle

<details>
<summary><b>Plantillas de carpetas</b></summary>

Escribe la estructura de carpetas como texto sangrado (una línea por carpeta, sangría = subcarpeta, `a/b` también vale), con los marcadores `{Nr}`, `{Name}`, `{Kunde}`, `{Jahr}`, `{Datum}` (número, nombre, cliente, año, fecha). Introduce el número y el nombre del proyecto y pulsa **crear carpetas**. En la versión portátil la carpeta se crea junto a la carpeta `OpenSuite`, es decir, en el USB directamente en la unidad, y desde ahí se puede arrastrar al PC. Las carpetas existentes solo se completan, no se sobrescribe nada. Los nombres no válidos en Windows (`CON`, `:` etc.) se neutralizan y `../` no puede salir de la carpeta de destino. En el navegador: elegir carpeta (Chrome, Edge) o como ZIP.

</details>

<details>
<summary><b>Códigos QR</b></summary>

Contenido: enlace, texto, wifi, contacto (vCard), correo, teléfono. Diseño: cuadrados, puntos redondeados o redondos, esquinas rectas, redondeadas o redondas, colores propios, fondo transparente, margen. **Imagen en el código:** la imagen llena el código, los módulos de datos quedan encima como puntos pequeños y los patrones de posición se mantienen completos (corrección de errores H automática). Logotipo en el centro. Guardar como PNG (1024 o 2048 px) o SVG, o copiar al portapapeles. La contraseña del wifi no se guarda.

La aplicación vuelve a leer cada código ella misma (jsQR, en dos resoluciones parecidas a las de un móvil) e indica «bien legible», «justo» o «no legible». Comprobado: clásico, redondeado, imagen en el código (tamaño de punto del 30 al 60 %) y logotipo hasta el 30 % bien legibles; un código con poco contraste se detecta correctamente como no legible. Los puntos redondos con enlaces muy largos dan «justo». Aun así, pruébalo con el móvil antes de imprimir.

</details>

<details id="recuperación-de-datos-openrecover">
<summary><b>Recuperación de datos (OpenRecover)</b></summary>

**Origen:** en la aplicación de escritorio, todos los discos duros, SSD, memorias USB y tarjetas con sus particiones, letras de unidad, SSD/HDD, conexión y disco del sistema; además imágenes de disco sin formato (`.img`, `.dd`, `.raw`). En el navegador solo imágenes, porque el navegador no puede leer unidades.

**Solo lectura:** cada origen se abre con `O_RDONLY`, no existe ninguna orden de escritura para orígenes, nada se formatea, repara ni se cambia en las particiones. Un sector de arranque destruido solo se sustituye por su copia de seguridad durante la lectura. En Windows, Linux y macOS, leer unidades requiere derechos de administrador: a petición, OpenRecover inicia un pequeño asistente (`electron/recover-helper.cjs`) con esos derechos que solo puede abrir y leer unidades; el resto de la aplicación sigue sin derechos de administrador. El asistente se conecta por `127.0.0.1` con una clave de un solo uso y se cierra con la aplicación. Se inicia con el aviso de UAC en Windows, con `pkexec` en Linux y con la petición de contraseña del sistema (`osascript`) en macOS. Si macOS sigue sin permitir la lectura, OpenSuite necesita acceso total al disco.

**Búsqueda rápida:** lee el propio sistema de archivos: NTFS (MFT con fixups, data runs, registros de extensión, archivos huérfanos, $MFTMirr como reserva), FAT12/16/32 (nombres largos, carpetas borradas, primer carácter perdido mediante la suma de control LFN), exFAT (grupos de entradas con suma de control, NoFatChain, zona horaria), ext2/3/4 (extents y listas de bloques, entradas borradas en el espacio sobrante del directorio, copias antiguas de inodos y directorios del journal). Los archivos FAT/exFAT borrados sin cadena de clústeres se suponen contiguos, saltando los clústeres ocupados, como hace The Sleuth Kit; se marcan con ≈ «ubicación estimada».

**Búsqueda profunda:** examina cada sector de 512 bytes en busca de cabeceras de archivo (JPEG, PNG, GIF, BMP, WebP, HEIC, MP4/MOV, MKV/WebM, AVI, WAV, MP3, Ogg, PDF, ZIP, DOCX/XLSX/PPTX, ODT/ODS/ODP, EPUB, DOC/XLS/PPT, RTF, 7z, TAR, SQLite) y comprueba la estructura completa de cada hallazgo. Opcionalmente solo en el espacio libre de una partición. Se puede pausar y reanudar; el progreso se guarda cada 20 s y al final (`Daten/OpenRecover/Sitzungen`). También reúne sectores de arranque y superbloques de particiones perdidas.

**Estado de cada archivo:** *intacto* (estructura comprobada por completo), *parcial* (truncado, hueco, sobrescrito), *dañado* (el contenido no encaja), *sin comprobar* (sin prueba para este tipo). No se estiman probabilidades de recuperación. Hay avisos para SSD (TRIM: los bloques borrados se leen como ceros), disco del sistema, unidades extraíbles (rechazar formatear o reparar), BitLocker/LUKS, sectores ilegibles y avisos SMART.

**Recuperar** solo a otra unidad física: destino y origen se comparan por número de disco y número de serie, se comprueba antes el espacio libre y nunca se sobrescriben archivos existentes. Cada archivo se calcula al escribirlo y se vuelve a leer y comparar en el destino. Informe en HTML, CSV y JSON con SHA-256, origen y notas. Si el destino se llena, la recuperación se detiene, se elimina el archivo a medias y lo ya recuperado se conserva. **Crear imagen** lee la unidad una vez, rellena con ceros los sectores ilegibles y guarda al lado un mapa de errores con SHA-256.

Límites: sin RAID/LVM/Storage Spaces, sin sistemas de archivos APFS/HFS+/ReFS (la búsqueda profunda sí funciona), unidades cifradas solo desbloqueadas; las unidades con daños mecánicos son para un laboratorio. El SSD interno de los Mac con chip de Apple o chip T2 está siempre cifrado por hardware, así que un escaneo en bruto no encuentra prácticamente nada; las unidades externas no se ven afectadas. La búsqueda profunda solo encuentra archivos fragmentados sin entradas del sistema de archivos hasta el primer hueco.

</details>

<details>
<summary><b>Las páginas independientes</b></summary>

El cálculo de iluminación, el planificador de alumbrado y el generador de esquemas son un archivo HTML cada uno (la antigua caja de herramientas Elektroplaner está en «Cálculos» desde la 0.8). `npm run sync:tools` los trae de la carpeta del Lichtplaner (o de `TOOLS_DIR`) a `public/tools/<id>/` y sustituye Google Fonts por tipografías incluidas (Barlow, SIL Open Font License), así funcionan sin conexión desde el USB. Sus datos se guardan como siempre en el almacenamiento del navegador, que en la versión portátil está en `Daten`.

</details>

<details>
<summary><b>USB: configuración, inicio automático, copia de seguridad</b></summary>

- **Preparar el USB** (ajustes): nombre de unidad e icono de OpenSuite, `OpenSuite starten.cmd` en la carpeta raíz del USB.
- **Inicio automático en este PC:** por seguridad, Windows no inicia nada por sí solo desde un USB (`autorun.inf` solo fija el nombre y el icono). Por eso en tu propio PC funciona un pequeño vigilante sin derechos de administrador (`%LOCALAPPDATA%\OpenSuite-Autostart`, entrada «OpenSuite USB» en las aplicaciones de inicio). Solo abre OpenSuite con los USB cuyo número de serie esté registrado. Al desactivarlo se elimina.
- **¿Ejecutar como administrador?** Al arrancar, OpenSuite lo pregunta discretamente arriba a la derecha. «Sí» lo reinicia con la confirmación de Windows (UAC). Se puede desactivar.
- **Copia de seguridad:** ajustes, biblioteca del Lichtplaner y, si quieres, los escaneos 3D en un ZIP. «NAS y datos» lo guarda en el NAS (carpeta `OpenSuite-Sicherungen`, las 5 últimas) y recupera la más reciente en un USB nuevo.

</details>

<details>
<summary><b>Actualizaciones</b></summary>

Al arrancar, OpenSuite consulta en GitHub Releases cuál es la última versión (solo el número de versión; sin internet no pasa nada). Si hay una más nueva, aparece abajo a la derecha «Actualización disponible» con **Actualizar ahora**, **Más tarde** y **Omitir**. Al actualizar se descarga `OpenSuite-Portable-<versión>.zip`, se descomprime en la carpeta Temp, OpenSuite se cierra y arranca un pequeño script de PowerShell (`electron/update.cjs`). Este espera a que OpenSuite se cierre, copia los archivos nuevos (`resources` y `locales` en espejo, `Daten` sin tocar) y vuelve a iniciar OpenSuite. Si algo falla, la versión anterior sigue funcionando y el registro queda en `Daten/Update-Fehler.log`. Si la carpeta del programa está protegida contra escritura, OpenSuite ofrece la página de descarga. Se puede desactivar en Ajustes → Actualizaciones. Para pruebas, `OS_UPDATE_URL` redirige la fuente.

Para que funcione, cada release debe incluir el ZIP como `OpenSuite-Portable-<versión>.zip` y la etiqueta debe llamarse `v<versión>` (tal como los genera `npm run dist`).

</details>

<details>
<summary><b>Portátil</b></summary>

- Al arrancar, la aplicación empaquetada crea `Daten` junto a `OpenSuite.exe` y lo escribe todo allí (incluidos el almacenamiento del navegador y las cachés). Nada acaba en `%APPDATA%`.
- Si la unidad está protegida contra escritura, usa la carpeta normal de datos de programa.
- `OpenSuite.exe --report` muestra dónde escribe y qué programas incluye.

Tras `npm run build`, la versión de navegador de la carpeta `dist/` puede servirse desde cualquier servidor web sencillo (por ejemplo, un NAS).

</details>

## Comprobado

- **En el navegador:** cada archivo de prueba en cada formato ofrecido, 168 comprobaciones, todas superadas.
- **Aplicación de escritorio** con `npm test`: 49 comprobaciones, todas superadas.
- **Recuperación de datos** con `npm run test:recover`: 170 comprobaciones con imágenes creadas en Linux con los controladores reales (NTFS con ntfs-3g, exFAT, FAT32, ext4 con el kernel, GPT, MBR, tabla de particiones borrada). Cada archivo de prueba borrado se encuentra y, tras recuperarlo, es idéntico bit a bit (SHA-256) al original, también uno fragmentado en tres partes. Además: archivos truncados, sobrescritos y dañados bien clasificados, ningún hallazgo inventado en datos aleatorios, búsqueda profunda interrumpida y reanudada igual a una continua, registros MFT y sector de arranque destruidos, errores de lectura, destino lleno, destino en la misma unidad rechazado, origen sin cambios, lista de unidades y asignación de unidad en Linux, Windows y macOS (APFS) con salidas del sistema simuladas. Nunca se escribe en unidades reales.
- **Versión portátil**, copiada a otra carpeta e iniciada desde allí: todos los programas, COLMAP y ffmpeg funcionan, los datos van a `Daten` y se superan las 13 comprobaciones del lanzador.

<details>
<summary><b>Qué se comprueba exactamente</b></summary>

En el navegador con `(await import('/tests/selftest.ts')).run({ media: true })` en la consola del servidor de desarrollo, entre otras:

| Comprobación | Resultado |
|---|---|
| PDF → DXF: línea 100/100 → 300/100 pt | 35,278/35,278 → 105,833/35,278 mm (exacto) |
| PDF → DXF: círculo r = 50 pt | 17,644 mm (esperado 17,639) |
| PDF → DXF a escala 1:100 | 7055,6 mm |
| Leer DXF: bloque insertado girado (90°) | exacto |
| Leer DXF: arco con bulge, MTEXT con salto de línea y diéresis, %%c → Ø | correcto |
| SVG → DXF: círculo, rectángulo, grupo girado, diéresis | a 0,005 mm |
| CSV con `;`, coma decimal, comillas y diéresis → JSON | correcto |
| JSON → XLSX → JSON | mismos datos |
| Unir PDF + imagen | 3 páginas |
| OBJ (6 cuadriláteros) → STL | 12 triángulos |

La aplicación de escritorio comprueba con `npm test`: ffmpeg, DOCX/Markdown → PDF, guardar sin sobrescribir, el lanzador, el Lichtplaner (lector DWG, proceso de cálculo), cada programa en su propia ventana, plantillas de carpetas, NAS por WebDAV contra un servidor de prueba local (carpetas, subida con diéresis, renombrar, descargar, borrar, contraseña incorrecta). Desde la 0.6 también: voz a texto (un dictado generado con la síntesis de voz de Windows, 5 de 5 palabras de prueba), ping al router, numerar fotos y deshacerlo, crear y restaurar una copia de seguridad, todas las ventanas nuevas. Con `OS_SELFTEST_SCAN=1`, además, fotos → 3D: 36 fotos renderizadas, todas utilizadas, unos 8800 puntos en 28 s.

Comprobado a mano: volumen de impresión 3D de una caja con tapa exacto (41 900,8 mm³), cubo STEP cerrado; todas las calculadoras eléctricas frente a cálculo manual; mandos (autorretención, guardamotor, inversión de giro con enclavamiento por pulsadores, estrella-triángulo a los 5 s, luz de escalera a los 10 s, circuito oscilante detectado); referencias CAD 2D (final, medio, intersección), medidas tecleadas, DXF de ida y vuelta; PDF con formulario, página girada y anotaciones; casa IFC con plantas y propiedades; caja fuerte (contraseña maestra incorrecta rechazada).

Regenerar los archivos de prueba: `npm run fixtures` (requiere Python con Pillow).

</details>

## Todavía no

- DXF → DXF en otra versión
- Fotos RAW, PowerPoint, ODT
- PDF → Word
- La vectorización está pensada para dibujos de líneas, no para fotos
- Fotos → 3D: la versión CUDA de OpenMVS trae CUDA consigo y solo necesita el controlador normal de NVIDIA (sin instalación ni derechos de administrador). Los PC sin NVIDIA calculan con el procesador. COLMAP CUDA no está incluido: en la prueba (RTX 5090) fue más lento que OpenMVS para los mapas de profundidad
- Análisis del PC: Windows no da temperaturas ni carga de la gráfica sin derechos de administrador
- Voz a texto: el alemán suizo se escribe en alemán estándar y el dialecto solo funciona en parte; el modelo pequeño se equivoca más a menudo que el preciso descargable
- Inicio automático solo en los PC donde se activó una vez
- Acta con IA: el modelo pequeño (4000 millones de parámetros, para que quepa en un USB FAT32) a veces confunde personas o fechas. Revisa siempre el resultado
- Escribir DWG (solo lectura); la prueba de DWG necesita un archivo propio (`OS_DWG=…`), los planos ajenos no forman parte del proyecto
- Lichtplaner en el navegador (necesita sustituir abrir/guardar/biblioteca sin escritorio)
- Abrir archivos `.lpj` con doble clic en la suite (sigue funcionando con el Lichtplaner independiente)
- Recuperación de datos: el acceso a unidades en Windows y macOS solo se ha probado con salidas del sistema simuladas, no con dispositivos reales; sin lectores RAID, LVM ni APFS/HFS+/ReFS; regenerar las imágenes de prueba requiere Linux con root (`tests/recover/make-images.sh`)

## Compilarlo uno mismo

```
npm install
# Fotos → 3D: COLMAP 4.2.1 (sin CUDA) de github.com/colmap/colmap en vendor/colmap-x,
# OpenMVS 2.4.0 de github.com/cdcseacave/openMVS: Windows_x64 en vendor/openmvs, Windows_x64_CUDA en vendor/openmvs-cuda
npm run sync:lux   # compilar el Lichtplaner y traerlo a programs/lux (busca ../Lichtplaner o Desktop\Lichtplaner, si no LUX_DIR)
npm run sync:tools # traer cálculo de iluminación, planificador de alumbrado y generador de esquemas a public/tools
npm run dev        # versión de navegador: http://localhost:5173
npm run app        # aplicación de escritorio (lanzador)
npm run dist       # versión portátil: release/OpenSuite/ y release/OpenSuite-Portable-<versión>.zip
npm test           # autoprueba de la aplicación de escritorio (ventanas invisibles)
npm run test:recover # recuperación de datos con imágenes de prueba (Node, sin unidades)
```

La aplicación web se vuelve a compilar automáticamente con cada push a `main` (`.github/workflows/pages.yml`).

<details>
<summary><b>Cómo se incluye el Lichtplaner</b></summary>

El Lichtplaner sigue siendo un proyecto propio con su propio control de versiones. `npm run sync:lux` lo compila y copia la aplicación terminada, sus funciones de escritorio (`electron/ipc.cjs`, `electron/preload.cjs`) y el icono en `programs/lux/`. OpenSuite lo inicia desde ahí en su propia ventana (`app://lux/`). Las funciones de escritorio (abrir, guardar, informe, biblioteca de luminarias, vigilancia de descargas) son el mismo código que en el propio Lichtplaner. En la suite, la biblioteca de luminarias está en `Daten/Lichtplaner/`.

Tras cambiar el Lichtplaner: `npm run sync:lux` y después `npm run dist`.

</details>

### Estructura

```
src/suite/        lanzador (biblioteca), diseño (claro/oscuro), ajustes, lista de programas, cambio navegador/escritorio
src/modules/      una carpeta por programa integrado
  convert/engine/ image, media, docs, data, cad, model3d
  recover/engine/ recuperación de datos: particiones, NTFS, FAT, exFAT, ext4, firmas (en un web worker)
programs/lux/     Lichtplaner incluido (de npm run sync:lux, no está en git)
electron/         lanzador y ventanas de programa, carpeta de datos portátil, ffmpeg, guardar, HTML → PDF
scripts/          sync-lux (traer el Lichtplaner), make-portable (carpeta USB y ZIP)
```

Un programa nuevo: crea una carpeta en `src/modules/` y regístrala en `src/suite/modules.tsx` (nombre, icono, color de portada, funciones). Un programa independiente como el Lichtplaner va en `programs/<id>/` y se registra en `PROGRAMS` dentro de `electron/main.cjs`.

## Licencia

GPL-3.0-or-later.
