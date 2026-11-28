# Babylon

<p align="center">
  <img src="source/babylon-banner.png" alt="Babylon Banner" width="100%">
</p>

> **Babylon** *(Pre-Alpha)* — Un editor de texto ambicioso para hacer *worldbuilding* y creación de historias complejas, organización y visualización del mundo mediante una torre de Babilonia hecha desde sus cimientos con hojas de papel que tú mismo escribes.

**Descripción corta:** Editor de novelas ligeras y *worldbuilding* en Rust con vista de página, pestañas de proyecto y formato `.novel`.

Desarrollado en **Rust** con `eframe` / `egui`, **Babylon** está pensado para escribir novelas ligeras y estructurar proyectos de largo aliento en un espacio de trabajo organizado por **Story**, **Characters** y **Worldbuilding**, con pestañas abiertas, vista de hoja ajustable y exportación limpia.

## Características principales

* **Espacio de trabajo categorizado:** Organiza tu proyecto en **Story**, **Characters** y **Worldbuilding**, con pestañas abiertas para cambiar de contexto sin perder el hilo de la historia.

* **Formato binario `.novel` (`novel_format.rs`):** Centraliza en un único archivo con firma propia los capítulos, personajes, *worldbuilding*, pestañas abiertas y configuración de página.

* **Compatibilidad con proyectos heredados:** Al abrir archivos de texto antiguos, conserva y lee configuraciones asociadas en `<archivo>.formato.json`.

* **Vista de página y formato tipográfico:** Controla tamaños de fuente para *canvas*, título y descripción/subtítulo, márgenes, interlineado, sangría, alineaciones, ajuste automático de hojas y zoom.

* **Sintaxis ligera para escritura y maquetación:**

  * **Alineación por párrafo:** Inicia un párrafo con `:i:` (izquierda), `:c:` (centro), `:d:` (derecha) o `:j:` (justificado).

  * **Estilos en línea:** Usa `**negrita**`, `//cursiva//`, `__subrayado__` y `~~tachado~~` dentro de un párrafo.

  * **Saltos de página:** Escribe `===` en su propia línea para forzar un salto de página.

* **Exportación limpia:** Genera una versión sin marcas de formato, alineación ni saltos de página lista para publicar o pegar en otro entorno.

* **Proyectos recientes (`recent_projects.json`):** Guarda automáticamente el historial de rutas recientes y limpia las que ya no existen en disco.

* **Fuentes personalizadas (`fonts/`):** Añade tipografías `.ttf` o `.otf` en la carpeta `fonts/` para adaptar la estética del manuscrito.

* **Preferencias:** Elige un tema (Oscuro, Medianoche, Claro) o personaliza los colores; se guardan en `preferences.json`.

* **Icono:** Coloca tu icono en `source/babylon.ico`.

* **Modo concentración:** Oculta distracciones (`F11` / `Esc`) para enfocarte en la escritura.

## Compilación y ejecución

Asegúrate de tener instalado el *toolchain* de **Rust** (`cargo` y `rustc`) y ejecuta en modo *release* para mejor rendimiento:

```bash
cargo run --release
```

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
| `Ctrl + L` / `Ctrl + E` / `Ctrl + R` / `Ctrl + J` | Alineación izquierda / centro / derecha / justificada | 
| `Tab` | Sangría manual | 
| `Ctrl + G` | Insertar raya (`—`) | 
| `Ctrl + 1` .. `Ctrl + 4` | Insertar `「」`, `『』`, `«»`, `…` | 
| `Ctrl + Enter` | Insertar salto de página (`===`) | 
| `Ctrl + Shift + Enter` | Insertar separador de escena | 

### Vista y enfoque

| Atajo | Acción | 
| ----- | ----- | 
| `Ctrl + +/-` o `Ctrl + rueda` | Ajustar zoom de la hoja | 
| `F11` / `Esc` | Entrar o salir del modo concentración | 

## Estado del proyecto y autoría

* **Fase:** Pre-Alpha (desarrollo activo; pueden cambiar formatos, atajos o estructuras internas).

* **Creador:** Metal