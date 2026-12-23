# GTC 1.0

Una consola para PC: arranca directo a una interfaz de consola (sin escritorio),
se maneja con mando, teclado y ratón, reproduce el tráiler de Minecraft a
pantalla completa y lanza Minecraft (Horizon) como su juego. Todo es local: la
cuenta **Gtc9355** se puede cambiar en Ajustes y no hay cuenta de Microsoft ni
launcher.

Todo vive en `/run/media/gt/ADATA/horizonos/`. Las dos imágenes finales están
en `/run/media/gt/ADATA/`:

## Alpha

La release [GTC 1.0 Alpha](https://github.com/ElGtcraft9/GTC/releases/tag/v1.0-alpha)
incluye las ISO Live e Installer. GitHub limita cada archivo a 2 GB, así que
cada ISO se publica comprimida con zstd y dividida en dos partes. Para
reconstruirla:

```sh
cat GTC-Live-1.0-x86_64.iso.zst.part-* | zstd -d > GTC-Live-1.0-x86_64.iso
cat GTC-Installer-1.0-x86_64.iso.zst.part-* | zstd -d > GTC-Installer-1.0-x86_64.iso
sha256sum -c SHA256SUMS.txt
```

| Imagen | Uso |
|---|---|
| `GTC-Live-1.0-x86_64.iso` | Consola lista para usar. No toca el disco: arranca en RAM con un overlay escribible. |
| `GTC-Installer-1.0-x86_64.iso` | Instalador gráfico al estilo de GTC. Detecta el disco, instala con un solo botón y deja GTC arrancando desde el disco. |

Las dos arrancan por **UEFI** (no hay BIOS heredada). El instalador crea una
tabla GPT con una partición EFI de 512 MiB (`GTCESP`) y una partición raíz ext4
(`GTCROOT`), copia el sistema, instala el cargador en la ESP e intenta añadir
una entrada de arranque con `efibootmgr` (si el firmware no la acepta, la ruta
extraíble `/EFI/BOOT/BOOTX64.EFI` sigue arrancando).

## Cómo se probó

Se usa QEMU (los binarios y OVMF están en `tools/qemu-root/`):

```sh
# Consola en vivo (headless, con capturas)
python3 tools/qtest.py --work /tmp/gtc-live \
  --iso /run/media/gt/ADATA/GTC-Live-1.0-x86_64.iso \
  --events "12:shot,13:right,14:shot,16:ret,40:shot" --duration 60

# Instalador sobre un disco vacío
truncate -s 10G build/inst.raw
python3 tools/qtest.py --work /tmp/gtc-inst \
  --iso /run/media/gt/ADATA/GTC-Installer-1.0-x86_64.iso \
  --disk build/inst.raw --events "14:shot,18:ret,22:shot,60:shot" --duration 150

# Arrancar el sistema instalado (sin ISO)
python3 tools/qtest.py --work /tmp/gtc-installed \
  --disk build/inst.raw --events "14:shot,20:shot" --duration 30
```

`tools/boot-test.sh` es el arnés antiguo con ventana GTK; `tools/qtest.py` es el
actual: arranca UEFI con OVMF, inyecta teclas por el monitor y guarda capturas.

Para el ciclo rápido de desarrollo del shell y del juego hay un initramfs de
prueba (`tools/test-init.c` → `build/test-initramfs.cpio.gz`) que monta
`build/rootfs` por 9p y ejecuta `/sbin/init`; así no hay que reconstruir la ISO
en cada cambio.

## Controles

Los mismos del launcher de referencia (`Roblox-rust-Launcher-main`, `mando.rs`,
`teclado.rs` y el bloque de entrada de `app/mod.rs`):

| Acción | Mando | Teclado / ratón |
|---|---|---|
| Mover foco / ajustar | Cruceta o stick izquierdo | Flechas |
| Aceptar | A (Sur) o Start | Enter, Intro numérico |
| Volver | B (East) o Select | Esc (clic derecho) |
| Información | Y (North) | I |
| Favorito / Mayús | X (West) | F |
| Pestaña anterior / siguiente | LB / RB | Q / E |
| Apuntar / pulsar | — | Ratón (relativo o tableta absoluta) |

El **modo PC** es el predeterminado; al conectar un mando la consola pasa
automáticamente a **modo Consola** (avisos y navegación con mando) y vuelve a
PC al desconectarlo. Ajustes › Control muestra el modo activo y si el teclado
y el ratón están detectados.

El stick izquierdo emite un paso por cruce (entra con |v| > 0,6 y no repite
hasta bajar de 0,3). En el teclado en pantalla: A escribe, B borra y cancela si
está vacío, Y escribe espacio, X alterna Mayús; el teclado físico escribe
letras, dígitos y `_`, Backspace borra, Enter acepta y Esc cancela. El nombre
de la cuenta debe tener 1–16 letras, dígitos o `_`.

## Qué hay dentro

- **Kernel Linux 7.4.0-horizonos**, compilado desde
  `/run/media/gt/ADATA/linux-master` con la configuración de
  `build/kernel/.config`: drivers de gráficos, sonido, red y entrada
  integrados; initramfs propio embebido; logotipo de arranque de GTC
  (`drivers/video/logo/logo_linux_clut224.ppm`). Línea de comandos:
  `console=tty0 console=ttyS0 quiet loglevel=3 preempt=full
  vt.global_cursor_default=0 fbcon=logo-count:1 fbcon=logo-pos:center`.
- **Initramfs propio** (`initramfs/init.c`, sin libc): si encuentra una
  partición ext4 con etiqueta `GTCROOT`, arranca directamente el sistema
  instalado (aunque el medio de instalación siga puesto). Si no, monta la ISO,
  abre `gtc/rootfs.ext4` con un dispositivo loop y un overlay temporal en RAM,
  expone la ISO en `/media/gtc-install` y pasa `GTC_INSTALLER=1` si la ISO trae
  el marcador `gtc/INSTALLER`.
- **Rootfs** (`rootfs-overlay/`): Arch Linux mínimo sin escritorio. `/sbin/init`
  monta lo básico, levanta udev, red (DHCP), D-Bus, Bluetooth y seatd, y
  arranca el shell (o el instalador si `GTC_INSTALLER=1`). Al salir, apaga.
  El volumen guardado en Ajustes se aplica a todas las tarjetas ALSA con
  `/usr/bin/gtc-volume`, y el kernel incluye los códecs HDA, AC'97 y USB audio.
- **Shell GTC** (`shell/`, Rust): dibuja directamente en `/dev/fb0` con
  tiny-skia y fuentes Barlow incrustadas; lee mando, teclado y ratón por
  `evdev`; reproduce el tráiler con `ffmpeg` en un hilo (solo se guarda el
  último fotograma) y lo compone con la interfaz en el mismo búfer. Pantallas:
  splash, Inicio (vídeo a sangre + estante), Ajustes (Cuenta, Pantalla, Sonido,
  Control, Red, Acerca de), teclado en pantalla, Energía, «Iniciando Minecraft»
  e instalador (Intro / Instalando / Listo / Error). El diseño está en
  `DESIGN.md`.
- **Sesión de juego** (`rootfs-overlay/usr/bin/horizon-session`): para el shell
  (suelta `/dev/fb0` y el vídeo), arranca `seatd` + `cage` como compositor
  kiosko y ejecuta Horizon a pantalla completa con
  `LIBSEAT_BACKEND=seatd`, `WLR_RENDERER=pixman` y render por software.
- **Instalador** (`rootfs-overlay/usr/bin/gtc-install`): un script bash que hace
  todo el trabajo y habla con el shell por líneas (`PROGRESS`, `DONE`, `ERR`).
  Nunca ofrece el disco del medio en vivo: el shell lo excluye leyendo
  `/proc/mounts`, y el script lo vuelve a comprobar.
- **Horizon (Minecraft 26.4.1 en Rust)**, modificado en
  `/run/media/gt/ADATA/horizon-main` y compilado en
  `/run/media/gt/ADATA/horizon-build/target/fast/`: nombre local por defecto `Gtc9355`,
  `/username <nombre>` persistente, idioma revisado y soporte de jugadores
  locales. Se instala en `/usr/share/horizon/` con sus recursos en
  `/usr/share/horizon/.local/horizon-client/26.4.1`; datos y partidas en
  `/var/lib/horizon/game`.
- **Ajustes** del shell en `/var/lib/gtc/settings.conf`.

## Compilar

```sh
./build-iso.sh
```

El script compila el shell en release si hace falta, construye el rootfs con
`tools/mkrootfs.py` a partir de los paquetes instalados en el host (más
`tools/pkgs/` para `cage`, `seatd`, `libdisplay-info` y `vulkan-swrast`),
instala el overlay, el shell, el juego y el tráiler, crea `rootfs.ext4`
(etiqueta `GTCROOT`), compila el initramfs, reconstruye el kernel con el
initramfs y el logotipo, y genera las dos ISO con `xorriso` (`GTCLIVE` y
`GTCINSTALL`). Borra las ISO antiguas de HorizonOS.

Requisitos en el host: `gcc`, `rustc`/`cargo`, `python3`, `ffmpeg`, `xorriso`,
`mtools`, `dosfstools`, `e2fsprogs`, `rsync` y los paquetes de Arch usados como
semillas. Para regenerar los recursos visuales: `python3 tools/make-assets.py`
(necesita `ffmpeg`).

## Auditoría

- `cargo test --release`: 12/12 (shell), incluidas navegación, teclado, cuenta,
  instalador e interacción.
- `cargo build --release` y `cargo clippy --release`: sin avisos (algunos
  lints de estilo se permiten a nivel de crate para no entorpecer el código
  de dibujo).
- `gcc -Wall -Wextra` sobre `initramfs/init.c`: sin avisos.
- `bash -n` sobre todos los scripts; `shellcheck` sin avisos (0.12.0).
- `tools/pnginfo.py` decodifica los PNG de captura para auditarlos sin
  abrirlos a mano.
- Pruebas en QEMU: ISO en vivo (shell, vídeo, cambio de foco, lanzamiento de
  Minecraft y vuelta al shell), ISO instalador (detección de disco,
  instalación completa en un disco vacío) y arranque del disco instalado.

## Estructura

```
initramfs/init.c              initramfs sin libc
rootfs-overlay/               overlay del sistema (init, sesión, instalador, etc.)
shell/                        shell Rust (fuentes, módulos, assets, tests)
tools/                        mkrootfs.py, make-assets.py, qtest.py, boot-test.sh, paquetes
build-iso.sh                  constructor de las dos ISO
DESIGN.md                     sistema de diseño de GTC
```

Los recursos originales de marca y vídeo están en `/run/media/gt/ADATA/assets/` y las
fuentes Barlow en `shell/assets/fonts/` (licencia OFL incluida).
