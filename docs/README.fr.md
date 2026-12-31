<div align="center">

[English](../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · **Français** · [Português (Brasil)](README.pt-BR.md)

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**Suivez la charge du CPU et du GPU, organisez vos tâches et surveillez trois serveurs dans un seul panneau.**

**Télécharger PulsePad**

[**Windows 10/11 x64 (.exe)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-windows-x64-setup.exe) · [**Ubuntu x86_64 (.deb)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-linux-amd64.deb) · [**macOS Apple Silicon (.dmg)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.dmg)

![PulsePad affiche le CPU, la mémoire, le GPU, le stockage, le réseau, les tâches, trois VPS et le mode Mini](images/overview-fr.png)

<sub>Mesures réelles sur le poste local et données d’exemple pour les tâches et les trois VPS. En bas, le mode Mini en thème sombre.</sub>

⭐ Si PulsePad vous est utile, donnez-lui une [étoile sur GitHub](https://github.com/1137725141/pulse_pad) pour le faire connaître.

Au premier démarrage, l’interface est en anglais. Choisissez l’une des huit langues dans **Settings → Language** (Réglages → Langue). Le changement est immédiat et votre choix est mémorisé.

</div>

## Pour commencer

- **[Comprendre un ralentissement](guide.en.md#compare-the-last-minute)** Dans **Suivi**, survolez un graphique pour comparer processeur, mémoire et réseau au même instant sur les **60 dernières secondes**. Ouvrez CPU ou Mémoire pour voir les dix premiers résultats. Cliquez sur un nom puis sur **+ Épingler** pour épingler jusqu’à trois éléments.

- **Repérez les processus qui utilisent le GPU** Si PulsePad détecte un GPU dédié sous Ubuntu ou Windows, activez **Réglages → Mesures → GPU dédié**. La carte indique la charge du GPU, la mémoire vidéo utilisée, la température et la consommation électrique. Ouvrez-la pour classer les processus par utilisation de la mémoire vidéo.

- **[Suivre le disque et le trafic](guide.en.md#follow-disk-usage)** **Disque** affiche les cinq sous-dossiers les plus volumineux à chaque niveau. [Réseau](guide.en.md#network-and-traffic) montre les cinq applications les plus actives en temps réel et classe les envois et réceptions du jour ou du mois.

- **[Créer une tâche à partir d’un extrait](guide.en.md#clipboard-and-privacy)** Dans **Mémo → Presse-pap.**, choisissez **+ Tâche** ou **+ Note** à côté du texte. Cliquez sur l’horloge d’une tâche pour planifier un rappel récurrent ou démarrer une séance de concentration.

- **[Réduire à une ligne](guide.en.md#mini-pill)** Cliquez sur **−** à côté de la roue dentée ou double-cliquez dans la partie vide de la barre de titre pour passer en mode **Mini**. Cliquez sur le processeur, la mémoire ou le débit pour ouvrir la fiche correspondante. Un second double-clic rétablit le panneau.

- **[Vérifier un serveur](vps.en.md)** Suivez jusqu’à trois machines dans **VPS**. Cliquez sur la latence pour revoir les cinq dernières minutes. L’agent facultatif en lecture seule donne accès à 24 heures d’historique des ressources, au classement des processus et aux quotas de trafic.

Le panneau fait 320 pixels logiques de large, ou 272 en mode compact. Cliquez sur le soleil ou la lune pour changer de thème ou suivez l’apparence du système. Chaque thème mémorise son opacité.

## Téléchargement et premier lancement

- **Windows** Lancez le programme d’installation puis ouvrez PulsePad depuis le menu Démarrer.
- **Ubuntu** Double-cliquez sur le DEB, choisissez Installer puis ouvrez PulsePad depuis le menu des applications.
- **macOS** Ouvrez le DMG, glissez PulsePad dans Applications et lancez-le depuis ce dossier.

Avec la version v1.12.0 ou antérieure, quittez l’application et installez la nouvelle version manuellement une fois. Vos réglages et vos notes sont conservés. Les prochaines mises à jour se font dans les réglages. La désinstallation conserve vos données.

Le programme d’installation Windows est sans signature. L’application Mac porte une signature ad hoc et n’est pas notariée. Vérifiez la source et suivez les consignes du système. [Vérifier le SHA-256 et migrer les raccourcis](install.md) · [SHA256SUMS.txt](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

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
