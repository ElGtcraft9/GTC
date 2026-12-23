# GTC · Sistema de diseño

**La idea:** *la consola se abre con una película*. GTC no tiene escritorio: al
encender, el tráiler de Minecraft ocupa toda la pantalla y la interfaz se apoya
encima con velos, texto y superficies neutras. El vídeo pone el color; la
interfaz solo usa oscuro tintado, blanco y cristal. Nada más compite con el
juego.

La referencia visual y de interacción es el launcher de
`Roblox-rust-Launcher-main`: héroe a sangre, pestañas de texto arriba, estante
de tarjetas con foco blanco, botón primario blanco, barra de pistas abajo.

## Principios

1. **El juego primero.** La consola se enciende en Inicio, con Minecraft
   enfocado: Enter/A y el juego arranca. Todo lo demás está a una pestaña.
2. **Mando, teclado y ratón son ciudadanos de primera.** El foco siempre se ve
   y nunca depende del ratón. Los controles son los mismos del launcher de
   referencia.
3. **Un solo gesto audaz.** El tráiler a pantalla completa es lo memorable;
   alrededor, silencio: superficies planas, filetes de 1 px, sin sombras.
4. **Sala de estar, no escritorio.** Composición fija de 1080p escalada a la
   pantalla; texto grande, márgenes amplios, lectura a tres metros.
5. **Respuesta inmediata.** Entrada por `evdev` con sondeo corto, doble búfer de
   fotogramas de vídeo (solo se guarda el último) y volcado directo a
   `/dev/fb0`. El foco responde en el mismo fotograma en que llega la pulsación.

## Color

Todo es neutro y oscuro, ligeramente azulado. **No hay color de acento**: el
foco es blanco puro; el arte aporta el color.

| Token | Valor | Uso |
|---|---|---|
| `BG` | `#0B0D12` | Fondo tintado |
| `SURFACE` / `SURFACE_HI` | `#12151C` / `#1A1F29` | Paneles, tarjetas, tarjeta enfocada |
| `STROKE` / `STROKE_HI` | blanco 12 % / 27 % | Filetes sobre vidrio |
| `TEXT` | `#F4F6F8` | Texto principal |
| `TEXT_2` | `#F4F6F8` al 66 % | Texto secundario |
| `TEXT_3` | `#F4F6F8` al 44 % | Texto terciario |
| `FOCUS` | `#FFFFFF` | Foco, botón primario, barra activa |
| `CRYSTAL` / `CRYSTAL_HI` | blanco 14 % / 25 % | Teclas, chips, botón secundario |
| `INK` | `#0A0C10` | Texto sobre blanco |
| `ERROR` / `OK` | `#FF8A80` / `#8FE3B0` | Estados |
| `BRAND` | `#2F6BFF` | Solo el logotipo; nunca como acento de UI |

## Tipografía

Una familia, dos anchos: **Barlow** (Regular, Medium, SemiBold) y **Barlow
Condensed** (SemiBold, Bold). Las fuentes van incrustadas en el binario del
shell (licencia OFL en `shell/assets/fonts/OFL-Barlow.txt`).

| Rol | Tamaño (diseño) | Estilo |
|---|---|---|
| Título del héroe | 92 | Condensed Bold |
| Título de pantalla | 60 | Condensed Bold |
| Sección / estante | 25 | Condensed SemiBold |
| Pestaña superior | 20 | SemiBold (activa) / Medium |
| Cuerpo / botón | 17–21 | Regular / SemiBold |
| Etiqueta / pista | 12.5–14.5 | Medium / SemiBold |

El logotipo es la imagen `gtc_full.png` (hexágono azul + palabra GTC blanca);
el icono es `gtc_mark.png`. Ambos se generan con `tools/make-assets.py` a partir
del logotipo original.

## Espacio y forma

- Rejilla de 8; margen lateral de pantalla 64; barra superior de 88; pistas
  inferiores de 64.
- **Solo dos formas:** esquinas de 6 px y círculos (avatares, teclas, puntos).
- Sin sombras. La profundidad se consigue con velos y con el vídeo de fondo.
- El lienzo de diseño es 1920×1080; se escala con `scale = min(w/1920, h/1080)`
  y queda centrado. El vídeo del héroe cubre toda la pantalla real (cortando
  los bordes si la relación no es 16:9); la interfaz, los textos y las
  superficies se dibujan en el lienzo y se centran sobre la pantalla.

## Pantallas

- **Splash:** marca GTC sobre negro con un resplandor azul tenue y una barra que
  se llena en 2,2 s. Cualquier tecla o botón la salta.
- **Inicio:** el tráiler a sangre (mudo, en bucle, con póster como respaldo si
  `ffmpeg` o el archivo no están). Velos: uno vertical que hunde la parte baja
  en el oscuro y otro horizontal a la izquierda para que el título se lea sobre
  escenas claras. Barra superior con logotipo, pestañas Inicio/Ajustes/Energía,
  fecha, reloj y cuenta. Título grande de la tarjeta enfocada, subtítulo, botón
  primario blanco con triángulo de play y estante con Minecraft, Ajustes y
  Energía. La tarjeta enfocada crece de 1,00 a 1,08 en 160 ms con borde blanco
  de 2,5 px; la anterior se encoge a la vez.
- **Ajustes:** título, rail izquierdo con las seis secciones (Cuenta, Pantalla,
  Sonido, Control, Red, Acerca de) y panel a la derecha. El rail marca la
  sección con una barra blanca; al entrar, el foco pasa a las filas del panel.
  - Cuenta: avatar con la marca, nombre, chip «Cuenta local», explicación, botón
    «Cambiar nombre» y ficha con UUID offline, ruta de guardado e inicio de
    sesión.
  - Pantalla: resolución real detectada, escala y relación de aspecto.
  - Sonido: volumen grande y barra ajustable.
  - Control: interruptor de vibración, mando detectado y recordatorio de mandos.
  - Red: interfaces de `/sys/class/net` con estado y MAC.
  - Acerca de: logotipo, versión, kernel, juego y cuenta.
- **Teclado en pantalla:** panel centrado sobre Ajustes atenuado. Filas
  `1234567890`, `qwertyuiop`, `asdfghjklñ`, `zxcvbnm.,-` y fila de teclas
  anchas Mayús / Espacio / Borrar / Aceptar. La tecla enfocada es blanca con
  texto oscuro; campo de texto con cursor parpadeante y desplazamiento si el
  nombre no cabe.
- **Energía:** tres tarjetas grandes (Suspender, Reiniciar, Apagar) con icono
  vectorial; la enfocada crece ligeramente y lleva borde blanco.
- **Iniciando Minecraft:** la marca con un arco giratorio, título y barra de
  pulso; se muestra antes de ceder la pantalla al compositor del juego.
- **Instalador** (`--installer`): misma marca y tipografía. Pantalla única con
  el disco de destino ya detectado (se puede cambiar con ◀▶), aviso en rojo de
  borrado y dos botones: **Instalar ahora** (primario, enfocado por defecto) y
  Apagar. Durante la instalación: anillo de progreso, porcentaje y paso actual.
  Al terminar: «GTC está instalado» con Reiniciar / Apagar. En error: mensaje,
  Reintentar / Apagar.
- **Toasts:** aviso flotante abajo a la derecha en la barra superior, con
  aparición y desaparición suaves (4 s).

## Componentes

- **Pestañas superiores:** texto, no píldoras. La activa es SemiBold blanca con
  subrayado blanco de 3 px; las demás, Medium al 66 %.
- **Botón primario:** rectángulo blanco de 6 px, texto oscuro SemiBold y, si
  está enfocado, un anillo blanco translúcido de 5 px alrededor.
- **Botón secundario:** cristal al 14 % (25 % enfocado) con borde de 1 px
  (2,5 px blanco enfocado).
- **Barra de pistas:** centrada abajo; cada pista es una tecla en cápsula de 6 px
  con texto blanco y su acción al lado en `TEXT_2`. Cambia entre mando y teclado
  según haya un mando conectado.
- **Iconos:** vectoriales, de un solo color, dibujados con la misma pluma
  (play, engranaje, energía, luna, reinicio, chevron, wifi, interruptor).

## Controles

Los mismos del launcher de referencia (`mando.rs`, `teclado.rs` y el bloque de
entrada de `app/mod.rs`):

| Acción | Mando | Teclado |
|---|---|---|
| Mover foco / ajustar | Cruceta o stick izquierdo | Flechas |
| Aceptar | A (Sur) o Start | Enter, Intro numérico |
| Volver | B (East) o Select | Esc (clic derecho) |
| Información | Y (North) | I |
| Favorito / Mayús | X (West) | F |
| Pestaña anterior / siguiente | LB / RB | Q / E |
| Apuntar / pulsar | — | Ratón (relativo o tableta absoluta) |

El stick izquierdo emite un paso por cruce: entra con |v| > 0,6 y no vuelve a
repetir hasta que baja de 0,3. Sin repetición automática mantenida. En el
teclado en pantalla: A escribe, B borra y cancela si está vacío, Y escribe
espacio, X alterna Mayús; el teclado físico escribe letras, dígitos y `_`
(Shift para mayúsculas), Backspace borra, Enter acepta y Esc cancela. El nombre
debe tener 1–16 letras, dígitos o `_`.

## Movimiento

Solo hay movimiento cuando algo cambia: el foco de las tarjetas (160 ms,
curva de salida cúbica), el arco del splash y del instalador, la barra de
pulso de «Iniciando», el cursor del campo de texto y el fundido de los avisos.
El vídeo del héroe corre a su ritmo (24 fps) sin bloquear la interfaz.
