# Legacy

Earlier versions of this project, kept for reference. Nothing here is used by
the current Rust version (Luxview), and nothing here is built or shipped.

| Item | What it is |
|---|---|
| `main.cpp`, `build.bat`, `run.bat`, `resource.rc`, `resource.res` | The Lite PDF Presentation app in C++ (Win32 + PDFium), built with MinGW |
| `Lite PDF Presentation.exe`, `dist/` | Release builds of the C++ app |
| `include/`, `lib/`, `bin/`, `pdfium.dll`, `args.gn`, `PDFiumConfig.cmake`, `VERSION` | The PDFium SDK the C++ app was built against (PDFium 157.0.8100) |
| `python_bak/` | The first version, written in Python (PyQt6 + PyMuPDF), with its virtual environment |

The presenter behaviour of the C++ app (second-screen slideshow, presenter
console, black screen, end-of-show flow) is the reference for Luxview's
presentation mode.
