# RecoveryRust

**Recover your lost photos, documents and videos — simply and safely.**

RecoveryRust is a lightweight file-recovery tool written entirely in Rust. It scans a
disk, USB stick or memory card **byte by byte** (a technique known as *carving*) and
rebuilds the files it finds by looking for their internal signatures — without ever
writing to the media being scanned.

It is a small, self-contained desktop application (a single portable executable),
inspired by the great [PhotoRec](https://www.cgsecurity.org/wiki/PhotoRec), with a
friendly guided interface.

> 💡 RecoveryRust is an independent project. It is **not** affiliated with PhotoRec or
> CGSecurity — it simply follows in the footsteps of that reference tool.

---

## Download

| Platform | What to download | Status |
| --- | --- | --- |
| **Windows** (10 / 11, 64-bit) | [`RecoveryRust.exe`](https://github.com/Batwee/RecoveryRust/releases/latest) from the latest **Release** | ✅ Available |
| **macOS** | — build from source (see below) | 🚧 Coming soon |
| **Linux** | — build from source (see below) | 🚧 Coming soon |

On Windows, the executable is **portable**: there is nothing to install — download it and
run it. All releases are published on the
[**Releases**](https://github.com/Batwee/RecoveryRust/releases/latest) page.

---

## Features

- **Simple and guided** — pick the drive to scan, the file types, then the destination
  folder. Recovery starts in a few clicks.
- **Completely safe** — the source media is only *read*: nothing is written or modified on
  the scanned device.
- **Sorted results** — recovered files are grouped by type (Image, Documents, Videos,
  Music) and then by format.
- **Clean results** — duplicates are removed and unusable files are set aside, so you keep
  the best copies.
- **Post-scan helpers** — rename recovered documents from their internal title, and rename
  JPEG photos by their EXIF capture date (`YYYYMMDD_001.jpg`).
- **10 languages** — French, English, Spanish, German, Portuguese, Italian, Dutch, Polish,
  Swedish and Czech.

## Supported formats

| Category | Formats |
| --- | --- |
| Images | JPEG, PNG, GIF |
| Documents | PDF, Word (`.docx`), Excel (`.xlsx`), OpenDocument (`.odt`, `.ods`), ZIP |
| Videos | MP4, AVI |
| Audio | MP3 |

Recovered files are checked for structural integrity so that only the usable ones are kept.

---

## Build from source

RecoveryRust is 100 % Rust and has **no external runtime dependency**. You only need a
recent stable [Rust toolchain](https://rustup.rs/) (Cargo included).

```bash
git clone https://github.com/Batwee/RecoveryRust.git
cd RecoveryRust
cargo build --release
```

The binary is produced at:

- Windows: `target\release\RecoveryRust.exe`
- macOS / Linux: `target/release/RecoveryRust`

Run the test suite with:

```bash
cargo test --workspace
```

---

## How it works

1. **Device** — choose the disk, USB stick or memory card where your files were.
2. **Formats** — select the file types to look for.
3. **Destination** — choose a folder on a *different* drive to save the results.
4. **Progress** — start the scan and follow it in real time.

> ⚠️ **Never recover files onto the same disk you are scanning** — doing so could overwrite
> the very data you are trying to save. The source is always opened read-only.

---

## Credits

RecoveryRust is developed by **Baptiste Garay**, from Montpellier (computer science teacher,
developer, IT maintenance). It is designed to be simple, fast and usable by everyone, as a
continuation of PhotoRec. Warm thanks to **Christophe Grenier**, the creator of PhotoRec,
for his reference work and for the inspiration.

## License

Released under the **GNU General Public License v2.0 or later** (`GPL-2.0-or-later`).
See the [LICENSE](LICENSE) file for details.

---

## En français

**RecoveryRust** récupère vos photos, documents et vidéos perdus — simplement et en toute
sécurité. Il analyse un disque, une clé USB ou une carte mémoire **octet par octet** et
reconstruit les fichiers reconnaissables par leur signature, sans jamais rien écrire sur le
support analysé.

| Plateforme | À télécharger | État |
| --- | --- | --- |
| **Windows** (10 / 11, 64 bits) | [`RecoveryRust.exe`](https://github.com/Batwee/RecoveryRust/releases/latest) depuis la dernière **Release** | ✅ Disponible |
| **macOS** | — à compiler depuis les sources | 🚧 À venir |
| **Linux** | — à compiler depuis les sources | 🚧 À venir |

Sous Windows, l'exécutable est **portable** : rien à installer, il suffit de le lancer.

**Compilation depuis les sources** (100 % Rust, aucune dépendance externe) :

```bash
git clone https://github.com/Batwee/RecoveryRust.git
cd RecoveryRust
cargo build --release
```

**Formats pris en charge** : JPEG, PNG, GIF ; PDF, Word (`.docx`), Excel (`.xlsx`),
OpenDocument (`.odt`, `.ods`), ZIP ; MP4, AVI ; MP3.

> ⚠️ **Ne récupérez jamais vos fichiers sur le disque que vous analysez** : vous risqueriez
> d'écraser les données à sauver. La source est toujours ouverte en lecture seule.

Développé par **Baptiste Garay** (Montpellier — enseignant en informatique, développeur,
maintenance informatique), dans le prolongement de **PhotoRec**. Merci à **Christophe
Grenier**, son créateur, pour son travail de référence et pour l'inspiration.
