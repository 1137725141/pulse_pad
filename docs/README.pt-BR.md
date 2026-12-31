<div align="center">

[English](../README.md) · [简体中文](README.zh-CN.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Español](README.es.md) · [Français](README.fr.md) · **Português (Brasil)**

<h1><img src="../assets/pulse_pad.svg" alt="" width="40" height="40" align="absmiddle"> PulsePad</h1>

[![Latest release](https://img.shields.io/github/v/release/1137725141/pulse_pad)](https://github.com/1137725141/pulse_pad/releases/latest) [![GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](../LICENSE) [![GitHub Stars](https://img.shields.io/github/stars/1137725141/pulse_pad?style=flat)](https://github.com/1137725141/pulse_pad) [![Desktop CI](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/1137725141/pulse_pad/actions/workflows/ci.yml)

**Acompanhe o uso da CPU e da GPU, organize tarefas e monitore três servidores em um único painel.**

**Baixar o PulsePad**

[**Windows 10/11 x64 (.exe)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-windows-x64-setup.exe) · [**Ubuntu x86_64 (.deb)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-linux-amd64.deb) · [**macOS Apple Silicon (.dmg)**](https://github.com/1137725141/pulse_pad/releases/latest/download/PulsePad-macos-arm64.dmg)

![PulsePad com CPU, memória, GPU, armazenamento, rede, tarefas, três VPS e modo Mini](images/overview-pt-BR.png)

<sub>Leituras reais do computador e dados de exemplo para as tarefas e os três VPS. Abaixo, o modo Mini com tema escuro.</sub>

⭐ Se o PulsePad ajuda você, dê uma [estrela no GitHub](https://github.com/1137725141/pulse_pad) para que mais pessoas o conheçam.

Na primeira vez, o PulsePad abre em inglês. Escolha um dos oito idiomas em **Settings → Language** (Ajustes → Idioma). A mudança é imediata e sua escolha fica salva.

</div>

## Primeiros passos

- **[Investigar lentidão](guide.en.md#compare-the-last-minute)** Em **Monitor**, passe o mouse sobre um gráfico para comparar CPU, memória e rede no mesmo instante dos últimos **60 segundos**. Abra CPU ou Memória para ver os 10 primeiros. Clique no nome e depois em **+ Fixar** para fixá-lo. É possível fixar até três itens.

- **Veja quais processos usam a GPU** Se o PulsePad detectar uma GPU dedicada no Ubuntu ou no Windows, ative **Ajustes → Monitoramento → GPU dedicada**. O cartão mostra o uso da GPU e da VRAM, a temperatura e o consumo de energia. Abra o cartão para ver os processos em ordem de uso da memória de vídeo.

- **[Conferir disco e tráfego](guide.en.md#follow-disk-usage)** Em **Disco**, explore as cinco maiores subpastas de cada nível. [Rede](guide.en.md#network-and-traffic) mostra os cinco aplicativos com maior tráfego em tempo real e listas separadas de envios e downloads de hoje ou do mês.

- **[Transformar um trecho em tarefa](guide.en.md#clipboard-and-privacy)** Em **Notas → Cópias**, escolha **+ Tarefa** ou **+ Nota** ao lado do texto copiado. Clique no relógio ao lado da tarefa para criar um lembrete recorrente ou iniciar uma sessão de foco.

- **[Usar uma só linha](guide.en.md#mini-pill)** Clique em **−** ao lado da engrenagem ou clique duas vezes na área vazia da barra de título para entrar no modo **Mini**. Clique na CPU, na memória ou na velocidade da rede para abrir os detalhes. Outro clique duplo restaura o painel.

- **[Verificar um servidor](vps.en.md)** Acompanhe até três máquinas em **VPS**. Clique na latência para ver os últimos cinco minutos de conexão. O agente opcional de somente leitura permite consultar até 24 horas de uso de recursos, os principais processos e as cotas de tráfego.

O painel tem 320 pixels lógicos de largura, ou 272 no modo compacto. Use o sol ou a lua para mudar de tema ou acompanhe a aparência do sistema. Cada tema mantém sua própria opacidade.

## Download e primeira execução

- **Windows** Execute o instalador e abra o PulsePad pelo menu Iniciar.
- **Ubuntu** Clique duas vezes no DEB, escolha Instalar e abra o PulsePad pelo menu de aplicativos.
- **macOS** Abra o DMG, arraste o PulsePad para Aplicativos e abra-o nessa pasta.

Se usa a v1.12.0 ou anterior, feche o aplicativo e instale manualmente uma vez. Suas configurações e notas serão mantidas. Depois, atualize pelas configurações. A desinstalação preserva seus dados.

O instalador do Windows não tem assinatura. O app para Mac tem assinatura ad hoc e não foi autenticado pela Apple. Verifique a origem e siga as instruções do sistema. [Verificar o SHA-256 e migrar atalhos](install.md) · [SHA256SUMS.txt](https://github.com/1137725141/pulse_pad/releases/latest/download/SHA256SUMS.txt)

## Atalhos do teclado

Com a janela em foco, use `Ctrl+1`, `Ctrl+2` e `Ctrl+3` para acessar as abas Monitor, Notas e VPS. No Mac, também dá para usar `⌘` no lugar de `Ctrl` nos atalhos abaixo.

- `Ctrl+T` adiciona uma tarefa, `Ctrl+N` cria uma nota e `Ctrl+F` pesquisa nas tarefas, nas notas e no histórico da área de transferência.
- `Ctrl+Shift+P` ativa ou desativa o modo de privacidade. Durante o compartilhamento de tela, ele oculta as anotações, os dados das máquinas e os nomes dos processos e pausa o registro da área de transferência.

## Dados e privacidade

- **No dispositivo.** Configurações, tarefas, notas e favoritos ficam em arquivos locais sem criptografia. O histórico guarda até 25 entradas de texto simples. As temporárias são descartadas ao sair do app. Clique em **Pausa 10 min** antes de copiar conteúdo sensível.
- **Conexões.** Você pode desativar a verificação de atualizações no GitHub ao iniciar. O monitoramento de VPS e os testes de rede são opcionais. Para medir a latência, use a porta de um serviço que já esteja no seu servidor. Conecte o agente por uma rede privada criptografada como o Tailscale. Mantenha a porta do agente e o token de acesso fora do alcance público.

## Uso de recursos

O PulsePad usa Rust, renderização por software com Slint e contadores nativos do sistema. Cada célula mostra o **uso médio de CPU em um núcleo / pico de memória do processo** no [Desktop CI da v1.9.0](development.en.md#reading-the-benchmarks).

| Modo | Ubuntu · Xvfb | macOS · Retina 2× |
| --- | ---: | ---: |
| Painel escuro | 0,197% / 22,01 MB | 1,106% / 24,73 MB |
| Mini | 0,115% / 21,99 MB | 0,378% / 19,07 MB |
| Oculto | 0,033% / 22,38 MB | 0,133% / 24,68 MB |

Cada execução teve 10 segundos de aquecimento e pelo menos 61 segundos de medição. O Linux informa o VmHWM e o macOS, o pico de memória física atribuída ao processo. Os resultados variam conforme o hardware, o sistema e a carga.

## Saiba mais

[Guia do aplicativo](guide.en.md) · [Configuração e diagnóstico de VPS](vps.en.md) · [Compilação e desempenho](development.en.md) (guias em inglês) · [Relatar um problema](https://github.com/1137725141/pulse_pad/issues)

Informe a versão do aplicativo, o sistema e os passos para reproduzir o problema. Oculte dados pessoais nas capturas e evite anexar arquivos de configuração ou notas.

## Licença

O PulsePad é distribuído sob a Licença Pública Geral GNU, versão 3 exclusivamente (GPL-3.0-only). Os componentes e recursos de terceiros mantêm suas respectivas licenças.

[Licença completa](../LICENSE) · [Avisos de terceiros](../THIRD_PARTY_NOTICES.md) · [Licenças e código-fonte correspondente](licensing.md)
