# Área de trabalho remota do COSMIC no CachyOS e no Arch Linux

Este servidor compartilha uma sessão Wayland já aberta. O cliente vê a tela que você escolher no COSMIC. A instalação preserva o compositor, o portal e o aplicativo de configurações da distribuição. A nova página fica em uma segunda versão do COSMIC Settings, instalada na sua conta.

## 1. Prepare o ambiente

Abra um terminal dentro da sessão COSMIC. Use uma versão atual do Rust estável. Se já usa rustup, confira a versão com `rustc +stable --version`. Se ainda não tem Rust, instale o pacote `rust` da distribuição ou use rustup.

Em um sistema atualizado, confira as dependências antes de compilar.

```bash
sudo pacman -S --needed base-devel git clang cmake pkgconf gettext openssl \
  libpipewire pipewire gstreamer gst-plugins-base gst-plugins-good \
  gst-plugins-bad gst-plugins-bad-libs gst-plugins-ugly \
  libxkbcommon libinput libxcb wayland libei fontconfig dav1d \
  xdg-desktop-portal xdg-desktop-portal-cosmic
```

Se já usa o driver NVIDIA, mantenha os pacotes compatíveis com a versão instalada. O [plugin NVCodec do GStreamer](https://archlinux.org/packages/extra/x86_64/gst-plugins-bad-libs/files/) precisa reconhecer a GPU para expor o codificador H.264. Confira com `gst-inspect-1.0 nvh264enc`. Para o teste pela CPU, use `gst-inspect-1.0 x264enc`.

## 2. Instale e faça o diagnóstico

Execute como usuário da sessão gráfica, sem sudo. A primeira compilação baixa as dependências e requer vários gigabytes livres.

```bash
git clone https://github.com/gilvbp/cosmic-ext-rdp-server.git
cd cosmic-ext-rdp-server
./scripts/install-user.sh --with-settings
./scripts/check-cosmic.sh nvenc
```

O instalador copia os aplicativos para `~/.local/bin` e registra um serviço do usuário. Ele preserva a configuração existente e mantém o serviço desligado numa instalação nova. Para instalar só o servidor e o editor, retire `--with-settings`.

O diagnóstico verifica Wayland, PipeWire, o serviço instalado e os portais ScreenCast e RemoteDesktop. Depois tenta gerar um quadro H.264 em 1920 × 1080 com o codificador solicitado. Não abre a porta RDP nem captura a tela.

- **1080p H.264 keyframe OK** com **NVENC** confirma a codificação na GPU. O próximo teste é conectar um cliente que negocie AVC420.
- Se o NVENC falhar, rode `./scripts/check-cosmic.sh software`. Se funcionar, use **Software** na aba **Vídeo** para separar o problema de codificação dos problemas de captura.
- **CHECK** ao lado de um portal indica que o teste não conseguiu acessar aquela interface na sessão atual. A presença da interface, por si só, não garante permissão para controlar a sessão.

## 3. Configure antes de compartilhar

Abra **Configurações do servidor RDP** no menu de aplicativos ou execute o comando abaixo.

```bash
~/.local/bin/cosmic-settings-rdp remote-desktop
```

Na versão instalada em paralelo, a página fica em **Sistema e Contas → Área de trabalho remota**. Clique em **Configurar RDP**. Para abrir o editor diretamente, execute `~/.local/bin/cosmic-ext-rdp-settings`.

1. Em **Segurança**, ative **Exigir autenticação em nível de rede** (NLA). Crie um usuário e uma senha exclusivos do RDP. Essas credenciais são independentes da conta Linux.
2. Em **Geral**, mantenha `127.0.0.1` e a porta `3389`. Deixe **Usar imagem de teste** desligado.
3. Em **Vídeo**, selecione **NVENC** se o teste passou. Comece com 30 FPS e 10 Mbps. Em **Recursos**, confira se deseja compartilhar áudio e área de transferência.
4. Clique em **Aplicar** e depois ative **Compartilhar a sessão atual**. Se o COSMIC solicitar, escolha o monitor e autorize o controle do mouse e do teclado.

A senha fica em texto simples no arquivo privado `~/.config/cosmic-ext-rdp-server/config.toml` (permissões 0600). Se você definiu `XDG_CONFIG_HOME`, o arquivo fica nessa pasta, dentro de `cosmic-ext-rdp-server`. Não publique o arquivo ou reutilize sua senha do sistema.

## 4. Conecte de outro computador

Se você já acessa a máquina com COSMIC por SSH, crie um túnel no computador cliente. Substitua `usuario@maquina-cosmic` pelo seu acesso SSH.

```bash
ssh -N -L 127.0.0.1:13389:127.0.0.1:3389 usuario@maquina-cosmic
```

Mantenha o terminal aberto. No Remmina ou em outro cliente RDP, conecte-se a **127.0.0.1:13389** com o usuário e a senha do RDP. A porta termina em **13389** no cliente e **3389** no servidor. Sem certificado próprio, o servidor gera um certificado autoassinado a cada início ou recarga. Para manter uma identidade estável, configure o certificado e a chave na aba **Segurança**.

Para acesso direto em uma rede privada, use o IP da interface desejada em **Geral** e mantenha a NLA ativada. Conecte o cliente ao IP escolhido e à porta 3389. O instalador não altera o firewall. Evite expor essa porta à internet. Por padrão, somente conexões locais são aceitas e as credenciais ficam vazias até você configurar a NLA.

## 5. Verifique a sessão e encerre

```bash
systemctl --user status cosmic-ext-rdp-server.service
journalctl --user -u cosmic-ext-rdp-server.service -b --no-pager
```

| O que aparece | O que verificar |
| --- | --- |
| `Live screen capture active` | O servidor recebeu a autorização de captura. |
| `Input connected through EIS` | Teste o ponteiro e o teclado no cliente. Sem EIS, a sessão pode ficar só para visualização. |
| `EGFX: H.264 encoder initialized` | Confira o campo `encoder_type`. Se o cliente não negociar AVC420, ele pode usar imagens bitmap. |
| Vermelho e azul invertidos | Altere **Inverter canais vermelho e azul** em **Vídeo** e aplique novamente. |
| A captura foi cancelada | A sessão é encerrada. Ative o compartilhamento novamente para escolher a tela. |

Alterar e reaplicar a configuração pode interromper a conexão. O portal pode lembrar o último monitor. Para encerrar, desligue a chave na página ou execute `systemctl --user stop cosmic-ext-rdp-server.service`. Esta versão compartilha a sessão já aberta e não faz login remoto na tela de entrada do sistema.
