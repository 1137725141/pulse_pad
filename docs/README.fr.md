<div align="center">

[简体中文](../README.md) · [English](README.en.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · **Français** · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**Surveillez votre ordinateur, prenez des notes et suivez vos serveurs dans un petit panneau sur le bureau.**

[Installation](#téléchargement-et-premier-lancement) · [Ubuntu x86_64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-linux-x86_64) · [macOS Apple Silicon](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.tar.gz) · [Windows x64](https://github.com/1137725141/pulse_pad/releases/latest/download/pulse_pad-windows-x86_64.exe) · [SHA256](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

![Moniteur, tâches et choix de la langue en thème clair, vue Mini en thème sombre](images/overview.png)

<sub>Quatre vues de la même fenêtre avec des données d’exemple.</sub>

⭐ Si PulsePad vous est utile, donnez-lui une [étoile sur GitHub](https://github.com/1137725141/pulse_pad) pour le faire connaître.

Au premier démarrage, l’interface est en anglais. Choisissez l’une des huit langues dans **Settings → Language** (Réglages → Langue). Le changement est immédiat et votre choix est mémorisé.

<sub>English · 简体中文 · 繁體中文 · 日本語 · 한국어 · Español · Français · Português (Brasil)</sub>

</div>

## Pour commencer

- **[Comprendre un ralentissement](guide.en.md#compare-the-last-minute)** Dans **Suivi**, survolez un graphique pour comparer processeur, mémoire et réseau au même instant sur les **60 dernières secondes**. Ouvrez CPU ou Mémoire pour voir les dix premiers résultats. Cliquez sur un nom puis sur **+ Épingler** pour épingler jusqu’à trois éléments.

- **[Suivre le disque et le trafic](guide.en.md#follow-disk-usage)** **Disque** affiche les cinq sous-dossiers les plus volumineux à chaque niveau. [Réseau](guide.en.md#network-and-traffic) montre les cinq applications les plus actives en temps réel et classe les envois et réceptions du jour ou du mois.

- **[Créer une tâche à partir d’un extrait](guide.en.md#clipboard-and-privacy)** Dans **Mémo → Presse-pap.**, choisissez **+ Tâche** ou **+ Note** à côté du texte. Cliquez sur l’horloge d’une tâche pour planifier un rappel récurrent ou démarrer une séance de concentration.

- **[Réduire à une ligne](guide.en.md#mini-pill)** Cliquez sur **−** à côté de la roue dentée ou double-cliquez dans la partie vide de la barre de titre pour passer en mode **Mini**. Cliquez sur le processeur, la mémoire ou le débit pour ouvrir la fiche correspondante. Un second double-clic rétablit le panneau.

- **[Vérifier un serveur](vps.en.md)** Suivez jusqu’à trois machines dans **VPS**. Cliquez sur la latence pour revoir les cinq dernières minutes. L’agent facultatif en lecture seule donne accès à 24 heures d’historique des ressources, au classement des processus et aux quotas de trafic.

Le panneau fait 320 pixels logiques de large, ou 272 en mode compact. Cliquez sur le soleil ou la lune pour changer de thème ou suivez l’apparence du système. Chaque thème mémorise son opacité.

## Téléchargement et premier lancement

Téléchargez ci-dessus le fichier adapté à votre machine et **SHA256SUMS.txt** de la même [version](https://github.com/1137725141/pulse_pad/releases/latest). Ouvrez un terminal dans le dossier de téléchargement. Le moniteur local et le bloc-notes fonctionnent sans compte ni serveur.

### Ubuntu · x86_64

Cette commande ne lance PulsePad que si la vérification réussit. Pour ajouter une icône au menu des applications, consultez le guide d’[installation à partir des sources](development.en.md#ubuntu).

```sh
grep '  pulse_pad-linux-x86_64$' SHA256SUMS.txt | sha256sum -c - &&
  chmod +x ./pulse_pad-linux-x86_64 &&
  ./pulse_pad-linux-x86_64
```

### Windows 10 / 11 · x64

Téléchargez **`pulse_pad-windows-x86_64.exe`** et le fichier de sommes de contrôle de la même version. Ouvrez PowerShell dans le dossier de téléchargement et lancez les commandes ci-dessous. Après vérification, double-cliquez sur le fichier. Rust n’est pas nécessaire. Choisissez un dossier accessible en écriture pour les mises à jour intégrées.

```powershell
$file = 'pulse_pad-windows-x86_64.exe'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
if ((Get-Content -LiteralPath SHA256SUMS.txt) -notcontains "$hash  $file") { throw 'SHA-256 mismatch' }
'SHA-256 OK'
```

L’exécutable n’est pas signé. Vérifiez la provenance et la somme de contrôle, puis suivez les consignes de sécurité de Windows. Les données sont dans `%LOCALAPPDATA%\PulsePad`. Windows affiche les débits, le trafic total et les sept derniers jours. Les classements par application sont disponibles uniquement sur Ubuntu et macOS.

### macOS · Apple Silicon

Pour une première installation, vérifiez l’archive `PulsePad-macos-arm64.tar.gz`.

```sh
grep '  PulsePad-macos-arm64[.]tar[.]gz$' SHA256SUMS.txt | shasum -a 256 -c -
```

Une fois le message `OK` affiché, décompressez l’archive, faites glisser **PulsePad.app** dans Applications et ouvrez-la. L’app porte une signature ad hoc et n’a pas été notariée par Apple. Si macOS bloque le premier lancement, assurez-vous de la provenance du fichier avant de choisir **Réglages Système → Confidentialité et sécurité → Ouvrir quand même**.

Sur les trois plateformes, cliquez sur la roue dentée puis sur **Mises à jour** pour rechercher les mises à jour. Relancer PulsePad affiche ou masque la fenêtre existante.

## Raccourcis clavier

Lorsque la fenêtre est active, utilisez `Ctrl+1`, `Ctrl+2` ou `Ctrl+3` pour ouvrir les onglets Suivi, Mémo ou VPS. Sur Mac, vous pouvez aussi remplacer `Ctrl` par `⌘` pour les raccourcis ci-dessous.

- `Ctrl+T` ajoute une tâche, `Ctrl+N` crée une note et `Ctrl+F` recherche dans les tâches, les notes et l’historique du presse-papiers.
- `Ctrl+Shift+P` active ou désactive le mode confidentiel. Pendant un partage d’écran, il masque les notes, les informations sur les machines et les noms des processus, et suspend l’enregistrement du presse-papiers.

## Données et confidentialité

- **Sur votre appareil.** Les réglages, tâches, notes et favoris sont enregistrés dans des fichiers locaux non chiffrés. Le presse-papiers conserve jusqu’à 25 entrées en texte brut. Les entrées temporaires disparaissent à la fermeture. Cliquez sur **Pause 10 min** avant de copier du texte sensible.
- **Accès au réseau.** Vous pouvez désactiver la recherche de mises à jour sur GitHub au démarrage. Le suivi des VPS et les tests réseau sont facultatifs. Pour mesurer la latence, utilisez le port d’un service existant sur votre serveur. Pour les ressources, utilisez un réseau privé chiffré comme Tailscale. Gardez le port de l’agent et son jeton d’accès privés.

## Consommation de ressources

PulsePad utilise Rust, le rendu logiciel de Slint et les compteurs du système. Chaque case indique la **charge moyenne sur un cœur / le pic de mémoire du processus** mesurés par [Desktop CI pour la v1.9.0](development.en.md#reading-the-benchmarks).

| Mode | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| Panneau sombre | 0,197 % / 22,01 Mo | 1,106 % / 24,73 Mo |
| Mini | 0,115 % / 21,99 Mo | 0,378 % / 19,07 Mo |
| Masqué | 0,033 % / 22,38 Mo | 0,133 % / 24,68 Mo |

Chaque essai comporte 10 secondes de préchauffage puis au moins 61 secondes de mesure. Linux fournit la valeur VmHWM et macOS le pic de l’empreinte mémoire physique. Les résultats varient selon le matériel, le système et la charge.

## Pour aller plus loin

[Guide du bureau](guide.en.md) · [Configuration et dépannage des VPS](vps.en.md) · [Compilation et performances](development.en.md) (guides en anglais) · [Signaler un problème](https://github.com/1137725141/pulse_pad/issues)

Indiquez la version, le système et les étapes pour reproduire le problème. Masquez les données privées dans les captures et évitez de joindre vos réglages ou vos notes.

## Licence

PulsePad est distribué sous la licence publique générale GNU, version 3 uniquement (GPL-3.0-only). Les composants et ressources tiers conservent leurs licences respectives.

[Licence intégrale](../LICENSE) · [Mentions relatives aux tiers](../THIRD_PARTY_NOTICES.md) · [Licences et code source correspondant](licensing.md)
