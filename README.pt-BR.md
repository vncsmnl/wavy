[English](README.md) · **Português**

<h1 align="center">
  <img width="112" alt="" src="src-tauri/icons/128x128@2x.png"><br>
  Wavy
</h1>

<p align="center">
  Um app pequeno que lembra você de beber água e fazer pausas enquanto trabalha.<br>
  Se você ignora a água, ele fica um pouco sarcástico.
</p>

<p align="center">
  <a href="https://vinicius.is-a.dev/wavy/?lang=pt"><b>Conheça o site</b></a>
</p>

<p align="center">
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/Windows-0078D4?logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0iI2ZmZiI%2BPHBhdGggZD0iTTEgMWgxMC40djEwLjRIMXpNMTIuNiAxSDIzdjEwLjRIMTIuNnpNMSAxMi42aDEwLjRWMjNIMXpNMTIuNiAxMi42SDIzVjIzSDEyLjZ6Ii8%2BPC9zdmc%2B&logoColor=fff&style=flat" alt="Windows"></a>
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/macOS-000?logo=apple&logoColor=fff&style=flat" alt="macOS"></a>
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/Debian-A81D33?logo=debian&logoColor=fff&style=flat" alt="Debian"></a>
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/Ubuntu-E95420?logo=ubuntu&logoColor=fff&style=flat" alt="Ubuntu"></a>
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/Fedora-51A2DA?logo=fedora&logoColor=fff&style=flat" alt="Fedora"></a>
  <br>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-B7410E?logo=rust&logoColor=fff&style=flat" alt="Rust"></a>
  <a href="https://tauri.app/"><img src="https://img.shields.io/badge/Tauri-24C8D8?logo=tauri&logoColor=fff&style=flat" alt="Tauri"></a>
  <a href="https://www.typescriptlang.org/"><img src="https://img.shields.io/badge/TypeScript-3178C6?logo=typescript&logoColor=fff&style=flat" alt="TypeScript"></a>
  <a href="https://sqlite.org/"><img src="https://img.shields.io/badge/SQLite-003B57?logo=sqlite&logoColor=fff&style=flat" alt="SQLite"></a>
  <a href="https://github.com/vncsmnl/wavy/issues"><img src="https://img.shields.io/github/issues/vncsmnl/wavy?logo=github&logoColor=fff&label=Issues&color=2DA44E&style=flat" alt="Issues"></a>
  <a href="https://github.com/vncsmnl/wavy/pulls"><img src="https://img.shields.io/github/issues-pr/vncsmnl/wavy?logo=github&logoColor=fff&label=PRs&color=8250DF&style=flat" alt="Pull requests"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/Licen%C3%A7a_MIT-1D6A99?style=flat" alt="Licença MIT"></a>
</p>

![O Wavy com a meta pela metade, com a meta cumprida e com o menu para registrar uma bebida](docs/images/widget.pt-BR.png)

## O que dá para fazer

- **Receber lembretes no seu horário.** Diga ao Wavy quando você acorda e dorme. O fim de semana pode ter um horário só dele, ou ficar sem lembretes. Sem tempo agora? Adie o lembrete, ou pause todos por 30 minutos, por mais tempo ou até a hora que você escolher.
- **Registrar um copo com um clique.** Use o botão do lembrete ou da janelinha. Clicou sem querer? É só desfazer. Você escolhe o tamanho do seu copo de sempre, e os Ajustes mostram de quanto em quanto tempo, mais ou menos, o Wavy vai lembrar você.
- **Ver como você está indo.** A água sobe conforme você bebe, e o histórico mostra a semana e o mês. Esqueceu de registrar um copo? Dá para adicionar depois, no dia de hoje ou em um dia que já passou.

  <img width="380" src="docs/images/history.pt-BR.png" alt="O histórico: sete dias como copos enchendo e as bebidas de hoje">

- **Fazer pausas curtas, se quiser.** Ligue lembretes para descansar os olhos, se alongar ou se mexer um pouco. Cada um começa desligado e pode mandar uma notificação ou só dar vida ao ponto do ícone: ele balança como uma gota, olha para os lados, se estica ou rola. A pausa para os olhos tem uma contagem de 20 segundos, que pode terminar com um som suave para você saber a hora de voltar.
- **Trabalhar sem apito o dia todo.** Os lembretes esperam você parar de digitar, mas só por alguns minutos. Se você sair da frente do computador, o da água espera a sua volta, e o tempo fora já conta como pausa. Água e pausas, juntas, ficam em até duas notificações por hora, fora um aviso de água que você adiar.
- **Claro ou escuro.** O Wavy segue o seu computador, ou você escolhe nos Ajustes.
- **Ter uma meta que faz sentido.** Responda a poucas perguntas para receber uma sugestão ou escolha a sua própria meta.

## Como são os lembretes

O primeiro é educado. Continue ignorando e o tom muda:

> Seu corpo agradeceria se você bebesse um pouco de água.

> O copo tirou férias ou você esqueceu de me avisar?

> "Daqui a pouco" já faz tempo.

> A ausência de registro foi encaminhada ao comitê de decisões questionáveis.

## Baixar

Abra a [página de versões](https://github.com/vncsmnl/wavy/releases/latest) e, em **Assets**, escolha o arquivo do seu computador. Na dúvida, no Windows, pegue o primeiro da tabela.

| Seu computador | Arquivo |
| --- | --- |
| Windows 10 ou 11, a maioria dos PCs | `x64-setup.exe` |
| Windows 11 em PC com chip ARM | `arm64-setup.exe` |
| Windows 10 de 32 bits | `x86-setup.exe` |
| Mac com chip Apple (M1 ou mais novo) | `aarch64.dmg` |
| Mac com processador Intel | `x64.dmg` |
| Debian ou Ubuntu | `amd64.deb`, ou `arm64.deb` para ARM |
| Fedora | `x86_64.rpm`, ou `aarch64.rpm` para ARM |

**O Windows e o Mac mostram um aviso na primeira vez que você abre o Wavy.** Isso acontece porque o Wavy não tem um certificado pago.

- **Windows:** clique em **Mais informações** e depois em **Executar assim mesmo**.
- **Mac:** feche o aviso, abra **Ajustes do Sistema → Privacidade e Segurança**, desça a página e clique em **Abrir Mesmo Assim**.

O [guia de instalação](docs/INSTALL.md), em inglês, tem mais detalhes.

Quando você termina a configuração, a janelinha do Wavy se abre uma vez para se apresentar. Depois disso, procure o ícone do Wavy perto do relógio no Windows ou na barra de menus no Mac. No Linux, escolha **Abrir o Wavy** no menu do ícone. Se não aparecer ícone, abra o Wavy de novo pela lista de aplicativos.

## Perguntas

**É grátis?** Sim, tudo.

**Preciso de conta ou internet?** Não. Os lembretes e os registros funcionam sem internet.

**Como fico sabendo de uma versão nova?** Uma vez por dia, o Wavy pergunta ao GitHub, o site onde ele é publicado, e avisa você se houver novidade. Ele não envia nada sobre você, mas o GitHub vê o seu endereço IP, como qualquer site. Nada é instalado sozinho: você decide se quer baixar. Se preferir, desligue **Buscar atualizações** nos Ajustes.

**Quem vê os meus dados?** Ninguém. Eles ficam no seu computador, e você pode exportar ou apagar tudo nos Ajustes. No Windows, a interface usa o Microsoft Edge WebView2, um componente do sistema com política de privacidade própria da Microsoft.

**Quais idiomas?** Português do Brasil e inglês. O Wavy segue o idioma do computador, e dá para trocar nos Ajustes.

**Café conta?** Você pode registrar, mas só a água conta para a meta.

**Isso é orientação médica?** Não. A meta sugerida é uma estimativa geral baseada em [referências publicadas](docs/SCIENTIFIC_REFERENCES.md). Os lembretes de pausa são para o seu conforto, e há poucas evidências sobre eles. Se não servirem para você, mude ou desligue. O Wavy não foi revisado por um profissional de saúde e não substitui um.

**Deu problema. E agora?** [Conte para a gente](https://github.com/vncsmnl/wavy/issues/new/choose). Pode escrever em português.

---

[Veja o que mudou em cada versão](CHANGELOG.md), em inglês. Quer ajudar ou compilar o app? Comece pelo [CONTRIBUTING](CONTRIBUTING.md), em inglês. O Wavy usa a [licença MIT](LICENSE).
