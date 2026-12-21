# CAD-Build

## Voraussetzungen

- `uv` installieren: <https://docs.astral.sh/uv/getting-started/installation/>
- Im Projektordner müssen `bike_hmi_3.stl`, `CAN Extension.xbf` und
  `RP2040-LCD-1.28.xbf` neben den `bike_hmi_*.py`-Dateien liegen.
- Internetzugang beim ersten Einrichten: CAD lädt seine Python- und
  Bibliotheksumgebungen über `uv`.

Die Modelle wurden mit `cad 0.11.25` erstellt. Diese Version installieren:

```bash
uv tool install 'cad==0.11.25'
cad --version
cad server start
```

Falls `cad` nach der Installation nicht gefunden wird, die von `uv` ausgegebene
PATH-Anweisung befolgen. `cad run` richtet die benötigten Integrationen
einschließlich build123d, bd_materials und trimesh automatisch ein.

## Alle aktuellen CAD-Dateien erzeugen

```bash
cad run build_outputs.py
```

STEP- und STL-Dateien werden nach `output/` geschrieben; gleichnamige Dateien
werden ersetzt. Die STL-Netze werden mit 0,02 mm Toleranz exportiert und auf
einen geschlossenen Körper geprüft. Degenerierte Dreiecke werden entfernt;
falls nötig, werden nahezu gleiche Knoten mit 0,0001 mm Genauigkeit
zusammengeführt. Der Build bricht ab, falls das Netz danach nicht geschlossen
ist oder sich das Volumen wesentlich verändert.

Alternatives Ausgabeverzeichnis, etwa für einen Testlauf:

```bash
cad run build_outputs.py --output-dir /tmp/bike-hmi-build
```

Das Skript erzeugt weder G-Code noch Slicer-3MF-Dateien; diese hängen von
Drucker, Material und Slicer-Einstellungen ab und werden nicht überschrieben.
Veraltete oder doppelte Exporte werden nicht wieder angelegt. Für den rechten
Seitentaster mit Rahmen wird nur STL exportiert, da das CAD-Modell eine
Topologiewarnung meldet.

## Prüfungen

```bash
cad run bike_hmi_3_check.py
cad run bike_hmi_assembly_check.py
cad run bike_hmi_cover_check.py
cad run bike_hmi_side_frame_check.py
cad run test_build_outputs.py
```

Die geometrischen Prüfungen ersetzen keinen Probedruck oder Dichtheitstest.
Die FDM-Prüfung meldet beim ASA-Oberteil dünne Stellen und bei den TPU-Rahmen
die absichtlich dünnen Trennschichten sowie Überhänge. Die allgemeine
Fertigungsprüfung ist deshalb nicht bestanden; insbesondere die Trennschichten
vor dem Druck in der Slicer-Vorschau kontrollieren.

Die zuvor vorhandene `output/bike_hmi_dichtring_originalnut.stl` ist nicht
geschlossen. Erst ein neuer Build ersetzt sie durch das geprüfte, bereinigte Netz.
