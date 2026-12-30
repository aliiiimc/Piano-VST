<img src="docs/icone.png" width="128" alt="Icône de Tine73">

# Tine73

Pianos électriques, claviers vintage, pianos acoustiques et synthés pour macOS et Windows, à jouer avec un clavier MIDI.

![Fenêtre de Tine73](docs/apercu.jpg)

- 26 sons : Rhodes, Wurlitzer, Pianet, CP80, Clavinet, orgues, pianos, nappes, basses, lead
- Effets : saturation, égaliseur, phaser, chorus, trémolo, Leslie, écho, réverbe, lo-fi
- Réglages personnels, favoris, import et export
- Toucher réglable, pour jouer sans appuyer fort
- Pensé pour l'Akai MPK Mini 3 : potards et pads déjà associés

Tine73 est une application autonome. Ce n'est pas encore un plugin VST utilisable dans un logiciel de musique.

## Construire l'application

Le même code sert aux deux systèmes.

### macOS

Il faut un Mac à puce Apple, [Rust](https://rustup.rs) et les outils en ligne de commande d'Apple.

```bash
./outils/construire.sh
```

L'application est créée dans `dist/Tine73.app`. Elle n'est pas validée par Apple : sur un autre Mac, il peut falloir passer par Réglages Système > Confidentialité et sécurité > Ouvrir quand même.

### Windows

Il faut Windows 10 ou 11 (64 bits), [Rust](https://rustup.rs) et les [outils de compilation C++ de Visual Studio](https://visualstudio.microsoft.com/fr/visual-cpp-build-tools/).

```powershell
powershell -ExecutionPolicy Bypass -File outils\construire.ps1
```

L'application est créée dans `dist\Tine73-Windows`, avec une archive zip à partager. Le dossier `sons` doit rester à côté de `Tine73.exe`. Le programme n'est pas signé : au premier lancement, Windows peut afficher un avertissement (Informations complémentaires > Exécuter quand même).

### Tests

```bash
cargo test --release
```

Le mode d'emploi est dans [LISEZMOI.txt](LISEZMOI.txt).

## Organisation du code

| Fichier | Rôle |
|---|---|
| `src/lib.rs` | Moteur sonore |
| `src/fx.rs`, `src/synth.rs` | Effets et sons calculés |
| `src/sounds.rs` | Catalogue des sons |
| `src/bank.rs`, `assets/` | Enregistrements |
| `src/library.rs` | Réglages, favoris et préférences |
| `src/main.rs`, `src/widgets.rs`, `src/menu.rs` | Interface |
| `src/audio.rs`, `src/midi.rs` | Sortie audio et clavier MIDI |
| `src/platform.rs` | Différences entre macOS et Windows |
| `outils/construire.sh`, `outils/construire.ps1` | Construction pour macOS, pour Windows |
| `examples/` | Outils : préparation des sons, mesures, icône, morceau de démonstration (`preparer` et `faux_mpk` : Mac seulement) |

## Licences et crédits

Le code de Tine73 est open source, sous [licence MIT](LICENSE). Les enregistrements et les bibliothèques gardent leurs propres licences, ci-dessous. La musique que tu fais avec Tine73 t'appartient.

### Enregistrements

Les enregistrements du dossier `assets/` appartiennent à leurs auteurs et gardent leur propre licence. Ils ont été modifiés : sélection, conversion, niveaux, justesse.

| Auteur | Œuvre | Dossiers | Licence |
|---|---|---|---|
| Hugo Kant | [Fender Rhodes Seventy Three](https://hugokant.com/samples/fender-rhodes) v1.2 | `hugo` | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) |
| Jeff Learman | [jRhodes3d](https://github.com/sfzinstruments/jlearman.jRhodes3d) | `jrhodes` | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| Greg Sullivan | [E-Pianos](https://github.com/sfzinstruments/GregSullivan.E-Pianos), SFZ par kinwie | `wurlitzer`, `pianet`, `cp80` | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) |
| Alexander Holm | [Salamander Grand Piano](https://github.com/sfzinstruments/SalamanderGrandPiano) V3, SFZ par kinwie | `queue` | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) |
| Versilian Studios | [VCSL](https://github.com/sgossner/VCSL) | `droit` | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) |

La liste des sons qui utilisent chaque enregistrement est dans [CREDITS.md](CREDITS.md), aussi visible dans l'application (bouton Crédits).

### Bibliothèques et polices

Tine73 utilise des bibliothèques Rust libres, dont [egui](https://github.com/emilk/egui), [cpal](https://github.com/RustAudio/cpal) et [midir](https://github.com/Boddlnagg/midir). La liste complète et le texte de chaque licence sont dans [LICENCES.txt](LICENCES.txt), fourni avec l'application.

Les marques citées appartiennent à leurs propriétaires. Tine73 n'est pas lié à elles.
