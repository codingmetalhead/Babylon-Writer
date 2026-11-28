# Babylon

<p align="center">
  <img src="source/babylon-banner.png" alt="Banner de Babylon" width="100%">
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Español</b> · <a href="README.pt.md">Português</a>
</p>

> **Babylon** *(Pre-Alpha)* — Un editor de texto ambicioso para hacer *worldbuilding* y crear historias complejas. Organiza y visualiza tu mundo mediante una torre de Babel construida desde sus cimientos con hojas de papel que tú mismo escribes.

Babylon está pensado para escribir novelas ligeras y proyectos de largo aliento. Reúne en un solo lugar tu historia, tus personajes, tu *worldbuilding* y tus recursos, escribe en una hoja ajustable y exporta texto limpio cuando termines.

## Primeros pasos

### 1. Instala

Ejecuta el instalador, o descomprime la versión portable y abre Babylon. No se necesitan permisos de administrador.

1. **Elige el idioma del instalador:** inglés, español o portugués.
2. **Lee el acuerdo de licencia.** El botón Next permanece deshabilitado hasta que lo aceptes.
3. **Selecciona "I accept the agreement"** y haz clic en **Next** para continuar.

<p align="center">
  <img src="source/examples/installation/en/installation_1.png" alt="Selección del idioma del instalador" width="32%">
  <img src="source/examples/installation/en/installation_2.png" alt="Acuerdo de licencia, sin aceptar" width="32%">
  <img src="source/examples/installation/en/installation_3.png" alt="Acuerdo de licencia, aceptado" width="32%">
</p>

### 2. Elige un proyecto

En la pantalla de inicio, abre un proyecto reciente o crea uno nuevo.

<p align="center">
  <img src="source/examples/usage/es/example_1.png" alt="Pantalla de inicio Project Studio" width="80%">
</p>

### 3. Elige una plantilla

Proyecto en blanco, Novela ligera (primer capítulo, ficha de protagonista y entrada de mundo listos) o Biblia del mundo (fichas de personajes y entradas de mundo). Luego ponle un nombre a tu proyecto.

<p align="center">
  <img src="source/examples/usage/es/example_2.png" alt="Selección de plantilla" width="80%">
</p>

### 4. Elige tu idioma y escribe

Babylon arranca en inglés. Cámbialo cuando quieras en **Preferencias**. Luego elige una sección a la izquierda, crea elementos con `+` y empieza a escribir. Guarda con `Ctrl + S`.

## Cómo usar Babylon

### Organiza tu proyecto

Tu proyecto tiene cuatro secciones: **Story**, **Characters**, **Worldbuilding** y **Resources**. Haz clic en `+` junto a una sección para añadir un elemento. Cada elemento abierto aparece como una pestaña, así puedes saltar entre un capítulo, una ficha de personaje y una nota del mundo sin perder tu lugar.

### Escribe y da formato

Escribe directamente sobre la hoja. Usa el panel de formato de la derecha para ajustar tamaño de hoja y márgenes, fuente, tamaño, interlineado, espaciado entre letras, sangría, alineación, cabecera y pie de página, y para ver tus estadísticas (páginas, palabras, caracteres).

<p align="center">
  <img src="source/examples/usage/es/example_3.png" alt="Editor con hoja y panel de formato" width="100%">
</p>

Abre u oculta los paneles laterales con los dos botones de la esquina superior derecha de la barra de menú:

* **Clic izquierdo** para mostrar u ocultar un panel.
* **Clic derecho** para hacerlo flotante o acoplarlo de nuevo. Un pequeño punto marca un panel flotante.

Usa el menú **Insertar** o los atajos de abajo para añadir comillas, rayas, saltos de página y separadores de escena.

### Marcas de formato

Escríbelas directamente en tu texto:

| Lo que quieres | Cómo escribirlo |
| ----- | ----- |
| Negrita | `**negrita**` |
| Cursiva | `//cursiva//` |
| Subrayado | `__subrayado__` |
| Tachado | `~~tachado~~` |
| Salto de página | `===` en su propia línea |
| Alineación de párrafo | Empieza el párrafo con `:i:` (izquierda), `:c:` (centro), `:d:` (derecha) o `:j:` (justificado) |

### Cabecera y pie de página

En el panel de formato puedes añadir una cabecera, un subtítulo y un pie de página. Estos comodines se reemplazan automáticamente: `{pagina}` (número de página), `{total}` (total de páginas) y `{titulo}` (título).

### Trabaja con varias pestañas a la vez

Cambia la opción **Distribución** de la barra inferior para dividir el editor en dos paneles (lado a lado o apilados). Arrastra pestañas entre paneles, o usa el menú ⋮ de un panel para elegir qué pestaña muestra. Cada panel conserva su propio zoom; el zoom afecta al panel que está bajo el cursor.

<p align="center">
  <img src="source/examples/usage/es/example_4.png" alt="Dos paneles lado a lado" width="100%">
</p>

### Cambia de vista

Usa la barra vertical de la izquierda:

* **Workspace:** Escribe sobre la hoja.
* **Board:** Ve tu proyecto como una pizarra de papeles unidos por hilos. Usa la rueda para acercar y alejar, y haz clic en un papel para viajar hasta él.

<p align="center">
  <img src="source/examples/usage/es/example_5.png" alt="Vista general del modo Board" width="100%">
</p>

Al seleccionar un papel aparece una tarjeta abajo con su título y su sección. Haz clic en **Open in editor** para editarlo, o en **Overview** (o pulsa `Esc`) para volver a la pizarra completa.

<p align="center">
  <img src="source/examples/usage/es/example_6.png" alt="Modo Board con zoom sobre un papel" width="100%">
</p>

### Exporta

Elige **Archivo → Exportar** (`Ctrl + M`) para obtener texto limpio, sin marcas de formato, etiquetas de alineación ni saltos de página, listo para publicar o pegar en otro lugar.

### Personaliza

* **Temas:** En **Preferencias**, elige Oscuro, Medianoche o Claro, o define tus propios colores.
* **Fuentes:** Copia archivos `.ttf` o `.otf` en la carpeta `fonts/` junto a Babylon para usarlos en tu manuscrito.
* **Actualizaciones:** Babylon te avisa cuando hay una versión nueva. Puedes desactivarlo en Preferencias.
* **Modo concentración:** Pulsa `F11` para ocultar distracciones y `Esc` para volver.

### Tus archivos

* Los proyectos se guardan como archivos `.novel`, que mantienen juntos tus capítulos, personajes, *worldbuilding*, pestañas abiertas y configuración de página.
* Los proyectos de texto antiguos siguen abriéndose, y su configuración guardada se recoge automáticamente.
* Babylon recuerda tus últimos 8 proyectos y elimina los que ya no existen.
* Si intentas cerrar con cambios sin guardar, Babylon te pregunta antes.

## Atajos de teclado

### Archivos y exportación

| Atajo | Acción |
| ----- | ----- |
| `Ctrl + N` / `Ctrl + O` / `Ctrl + S` | Nuevo / Abrir / Guardar |
| `Ctrl + Shift + S` | Guardar como |
| `Ctrl + M` | Exportar texto limpio |

### Formato, puntuación y estructura

| Atajo | Acción |
| ----- | ----- |
| `Ctrl + L` / `Ctrl + E` / `Ctrl + R` / `Ctrl + J` | Alinear a la izquierda / centro / derecha / justificado |
| `Tab` | Sangría manual |
| `Ctrl + G` | Insertar raya (`—`) |
| `Ctrl + 1` .. `Ctrl + 4` | Insertar `「」`, `『』`, `«»`, `…` |
| `Ctrl + Enter` | Insertar salto de página (`===`) |
| `Ctrl + Shift + Enter` | Insertar separador de escena |

### Vista y enfoque

| Atajo | Acción |
| ----- | ----- |
| `Ctrl + +/-` o `Ctrl + rueda` | Ajustar el zoom de la hoja |
| `F11` / `Esc` | Entrar / salir del modo concentración |

## Compilar desde el código fuente

Instala el *toolchain* de **Rust** y ejecuta:

```bash
cargo run --release
```

Para crear el `.zip` portable y el instalador en Windows (requiere Inno Setup):

```powershell
.\build-release.ps1
```

## Estado del proyecto

* **Fase:** Pre-Alpha. El desarrollo está activo, así que los formatos, atajos y funciones pueden cambiar.
* **Creador:** Metal
* **Licencia:** MIT