# Adendo — Múltiplas filiações, lealdade percebida, cisões e tomadas por dentro

**Estado:** este arquivo complementa, sem modificar, a documentação original.
Ele tem duas partes de natureza diferente, e a diferença importa:

- a **Parte A** descreve regras **implementadas** na sexta rodada de 2026-12-14
  (ainda "in progress" no [ledger](progress/stage2-ledger.md)). Implementado não
  significa aceito: várias escolhas ali são do coordenador e estão marcadas como
  não confirmadas pelo usuário;
- a **Parte B** é uma **proposta de desenho** para o item A11 do
  [plano](plans/2026-12-02-arrears-and-debt-recovery.md), "breakaways and
  takeovers". **Nada dela está construído.** As respostas do usuário estão
  citadas literalmente; a leitura do coordenador continua rotulada "a confirmar".

O adendo não descreve nenhum jogo nem copia conteúdo de terceiros. Os exemplos
do usuário citaram facções de um jogo comercial apenas como ilustração; aqui
elas são substituídas por descrições neutras (uma ordem, uma loja secreta, um
culto, uma polícia, uma quadrilha).

**O que este adendo estende:**
[FDE-03](../FDE_Documentacao_v0.2/docs/03_npcs_necessidades_autonomia.md) § 2
previu `membership` singular no MVP e a evolução para "relações explicitamente
tipadas" em múltiplas afiliações formais; a Parte A é essa evolução.
[FDE-04](../FDE_Documentacao_v0.2/docs/04_faccoes_governanca_ciclo_de_vida.md)
§ 7 definiu as políticas `fixed`, `internal_only` e `dynamic` e as condições
para cisão; a Parte B propõe o que alimenta essas transformações (lealdade,
suspeita, distância) e acrescenta a tomada por dentro, que o FDE-04 não trata.

## 1. Motivação e fronteiras

Uma pessoa pode pertencer a mais de uma organização: um guarda que também é de
uma irmandade, um escrivão que serve em segredo a uma quadrilha. O que os
outros acham da lealdade dela não é o mesmo que a lealdade verdadeira, e a
distância entre as duas coisas é o que produz desconfiança, denúncia, expurgo,
deserção e, no limite, cisão ou tomada de uma organização por outra.

Fronteiras que valem para as duas partes:

1. **O núcleo guarda fatos.** Quem pertence a quê, desde quando, se é segredo,
   quem sabe do segredo, quanto a pessoa sente por cada organização e quão leal
   cada observador a considera. O núcleo valida limites e referências.
2. **O host decide política.** Quem pode entrar em quê, o que move a lealdade,
   o que acontece quando um segredo é descoberto, quem expulsa e quem julga
   pertencem à tabela do regime (`RegimeConfig.allegiance`, no runtime), não ao
   núcleo. O comentário de abertura de
   `crates/fde-core/src/world/allegiance.rs` diz exatamente isso.
3. **Invariantes não são configuráveis.** Lealdade fica entre 0 e 100; uma
   pessoa morta não aprende segredo; ninguém "sabe" de si mesmo; histórico de
   filiações encerradas é preservado; nenhuma regra cria recurso, pessoa ou
   cargo do nada. Um cenário não pode desligar isso.
4. **Todo número é configuração de cenário.** Limiares, chances, prazos e
   margens são declarados, validados e versionados. Este adendo não fixa
   nenhum valor; onde o código usa um, ele vem da tabela.
5. **Determinismo.** Sorteios usam a semente do mundo, a pessoa, o tick e um
   sal fixo; coleções são ordenadas; não há relógio de parede.
6. **Conhecimento não é telepatia** (FDE-04 § 6). O motor e a auditoria veem
   tudo; personagens e organizações só agem sobre o que alguém vivo descobriu
   e teve tempo de contar.

---

# Parte A — IMPLEMENTADO

Fontes: `crates/fde-core/src/people.rs` (`Relations`, `Affiliation`),
`crates/fde-core/src/world/allegiance.rs`,
`crates/fde-core/src/world/founding.rs`,
`crates/fde-runtime/src/regime/allegiance.rs`,
`crates/fde-runtime/src/prison.rs` (`Turned`, `Insiders`, `Expulsion`) e o
ledger, entrada "2026-12-14 — arrears, sixth round (in progress)".

## 2. Uma filiação principal e outras filiações

**Decisão do usuário (literal):** "One main, several others (Recommended)".
Em português: cada pessoa tem uma filiação principal, que é a que todas as
regras já existentes leem, e pode ter outras, cada uma com início e fim
próprios.

**Regra.** A filiação principal continua em `Relations.membership`. As demais
ficam em `Relations.affiliations`, uma lista de `Affiliation`:

| Campo | Significado |
|---|---|
| `organization` | a outra organização |
| `since` | tick de início |
| `ended` | tick de fim, se terminou; a linha permanece no histórico |
| `secret` | aberta (falso) ou secreta (verdadeiro) |
| `loyalty` | o que a pessoa sente por ela, 0 a 100 |
| `known_to` | quem descobriu o segredo e em que tick |

Comandos do núcleo: `World::affiliate` (cria), `end_affiliation` (encerra) e a
consulta `affiliation`. O núcleo recusa: organização inexistente ou dissolvida,
pessoa que não está viva, segunda filiação em andamento na mesma organização e
filiação adicional na própria organização principal.

**Eventos.** Estes comandos do núcleo não emitem evento nem guardam recibo; a
história fica nas próprias linhas (`since`, `ended`).

**Escolhas do coordenador, não confirmadas:** uma filiação adicional **não**
cria linha na lista de membros da organização, e por isso toda regra antiga
continua lendo só a principal; não há diário de recibos para essas mudanças.

**Lacunas conhecidas:** não existe comando de host para tornar alguém agente;
hoje um cenário declara isso no mundo inicial, ou a regra do refém (§ 9) cria.
"Offices need main membership" (resposta do usuário) vale apenas como
consequência: cargos acompanham a linha de membro, que só existe para a
filiação principal; não há uma verificação nova.

## 3. Aberta ou secreta, e quem sabe

**Decisão do usuário (literal):** "Secret, known per observer". Em português:
uma filiação adicional é aberta ou secreta, e o mundo registra quem sabe de
cada secreta.

**Regra.** Uma filiação aberta é conhecida de todos os vivos. Uma secreta é
conhecida apenas de quem está em `known_to`. `World::learn_affiliation` registra
que um observador vivo descobriu (guarda o primeiro tick e não o sobrescreve);
`knows_affiliation` responde se um observador vivo sabe;
`disclose_affiliation` torna a secreta aberta.

**Consequência importante:** um observador morto não "sabe" de nada
(`knows_affiliation` exige que esteja vivo). É isso que dá sentido a silenciar
quem descobriu (§ 6).

**Lacuna (observada no código, não registrada no ledger):** os próprios membros
da organização secreta não constam como conhecedores; `known_to` nasce vazio.
Nenhuma regra construída depende disso, mas a Parte B precisará decidir se
companheiros de uma loja secreta se conhecem entre si.

## 4. Lealdade verdadeira por filiação

**Regra.** `Relations.loyalty` é o que a pessoa sente pela organização
principal: cheia (100, `FULL_LOYALTY`) enquanto nada a mover. Cada
`Affiliation.loyalty` é o que sente por aquela outra organização. Consulta:
`World::loyalty(pessoa, None)` para a principal, `Some(org)` para outra.
Mudança: `shift_loyalty`, sempre presa entre 0 e 100.

**Leitura do coordenador, a confirmar** (do plano): "A person sides with the
higher one; character says who acts on it" — a pessoa fica do lado da lealdade
maior, e o caráter diz quem age por isso. No código construído, "ficar do
lado" aparece em três lugares: o guarda que ajuda a organização dos presos
(§ 9), a mudança de organização principal (§ 8) e `controller_of` (§ 10).

**Lacuna:** o núcleo não tem regra que mova a lealdade verdadeira ao longo do
tempo. Hoje ela só muda quando um refém é virado (§ 9) e quando alguém troca de
organização principal (§ 8). O que a desgasta ou recupera é matéria da Parte B.

## 5. A lealdade vista por cada observador

**Decisão do usuário (literal):** "We could fuse 1 and 3 in a way that
classifies percieved loyalty per observer. Like a suspicious guard might have
its loyalty under scrutiny by closest pals but two steps above leadership seems
his like any ordinary officer." Em português: a lealdade percebida é
classificada por observador. Um guarda suspeito pode estar sob o olhar atento
dos colegas mais próximos enquanto, dois degraus acima, a liderança o vê como
um oficial qualquer.

**Regra.** `Relations.seen` guarda, para cada observador, quão leal à
organização principal ele considera a pessoa. A ausência de linha significa a
visão comum, cheia. `World::seen_loyalty` consulta; `shift_seen_loyalty` move,
e remove a linha quando a visão volta a cheia.

**Colegas sem cargo e ocupantes de cargo.** No runtime, a função `fellows`
define "quem trabalha ao lado": os membros vivos da organização principal que
**não** ocupam cargo nela. Quando algo transparece do que um infiltrado faz
por outra organização, `suspect` reduz em `Allegiance.suspicion` a lealdade
vista **apenas por esses colegas**. Os ocupantes de cargo continuam com a visão
cheia. Essa é a leitura do coordenador do trecho "closest pals" contra
"leadership", ainda a confirmar.

**Evento.** A queda da lealdade vista não emite ato próprio; ela aparece
depois, quando leva alguém a descobrir (§ 6).

**Lacunas:**

- O único ato suspeito que existe hoje é o do guarda infiltrado na cadeia cuja
  revista "não acha nada" (§ 9). Nenhuma outra conduta chama `suspect`.
- Nada recupera a lealdade vista: a suspeita só cai.
- A "proximidade" é binária (sem cargo, com cargo). Não há graus de hierarquia
  nem lugar de trabalho, apesar de o usuário falar em "two steps above".
- (Observado no código.) `seen` é a visão sobre a lealdade à organização
  principal, mas não é zerado quando a pessoa troca de principal (§ 8): a
  desconfiança dos antigos colegas fica registrada como se fosse sobre a nova.

## 6. Suspeitar, descobrir, denunciar, silenciar

Tudo isto é a vez (`run`) de quem tem mais de uma filiação, em
`crates/fde-runtime/src/regime/allegiance.rs`, e só vale para filiações
**secretas** de quem tem organização principal.

**Descobrir.** Um colega sem cargo que considere a pessoa leal em
`Allegiance.scrutiny_at` ou menos olha mais de perto e descobre a filiação
secreta com chance `find_chance` em cem, a cada período. Ato `found_out`
(campos `person`, `organization`, `main`, `by`).

**Denunciar.** Quem sabe, está vivo e é membro da organização principal do
suspeito conta à organização depois de `report_ticks` desde que soube. O
segredo vira aberto. Ato `reported` (com `by`). Esta é a leitura do
coordenador, a confirmar: "The organization knows only once a living member who
knows has had time to report."

**Silenciar.** Fala do usuário (trecho literal, sem os nomes do jogo): "There
could be some awesome way like you kill someone that find out you are
undercover and you keep your secret identity." Em português: matar quem
descobriu antes que conte preserva a identidade secreta.
Regra: enquanto o conhecedor não denunciou, o descoberto, se estiver dentro
dos limites de caráter de `Silence.who` (um `LeaderGate`: traço e faixa) e não
estiver detido, mata o conhecedor com chance `Silence.chance` em cem por
período. É uma agressão real (`World::assault` com dano de morte), portanto
fica no registro de agressões como qualquer outra. Ato `silenced` (com
`victim`). Morto o único que sabia, ninguém denuncia.

**Eventos.** Todos os atos do tick saem em **um** evento `regime_allegiance`,
com a lista `acts`.

**Lacunas:**

- Só colegas sem cargo descobrem; um ocupante de cargo nunca investiga.
- Conhecedores que não são membros da organização principal do suspeito nem
  denunciam nem são silenciados.
- A morte do conhecedor é um homicídio no registro, mas nenhuma regra
  construída liga essa morte de volta à suspeita sobre o assassino.
- O replay mostra os atos de `regime_allegiance` desde 2026-12-14 (A13; ver § 20).

## 7. Pares proibidos, organizações hostis, expulsão e julgamento

**Decisão do usuário (literal):** "Forbidden pairs are declared, Offices need
main membership, Hostile organizations expel", e: "Forbidden pairs are mostly
scenarios dependant in a way that is both robust and obvious." Em português: os
pares proibidos são declarados pelo cenário, de forma robusta e óbvia; cargos
exigem a filiação principal; organizações hostis expulsam. O usuário
acrescentou que um agente infiltrado ainda pode entrar na organização rival
para cumprir seus objetivos: a proibição vale para o membro **aberto**, e o
caminho do agente é a filiação secreta.

**Regra.**

- `Allegiance.forbidden`: pares de organizações que não podem compartilhar um
  membro aberto (menor id primeiro, ordenados, únicos, no máximo 32).
- Organizações **hostis** entre si também não podem: basta que, em qualquer dos
  dois sentidos, a relação tenha hostilidade maior que confiança (grafo de
  relações do FDE-04 § 8).
- Com `Allegiance.expels` ligado, a organização **principal** expulsa o membro
  que **abertamente** pertence a uma organização proibida para ela. Ato
  `expelled`. A saída é registrada pelo comando existente de desligamento, com
  recibo.
- Com `Allegiance.tried` declarado (um prazo em ticks), o expulso é levado a
  julgamento e custódia: caso `treason:{pessoa}:{tick}`, prova
  `expelled:{organização}:{pessoa}`, origem `organization_record`, tratado pelo
  fluxo de justiça já existente. O estado salvo `expelled` guarda a pendência.

**Escolha do coordenador, não confirmada:** o tribunal é o da **primeira**
tabela de recuperação do regime. Não é necessariamente o tribunal da
organização traída.

**Lacunas (observadas no código):**

- A proibição não impede a entrada. `World::affiliate` não consulta pares
  proibidos (por desenho: é política do host), e o runtime só age **depois**,
  expulsando. Com `expels` desligado, um par proibido ou hostil não tem efeito
  nenhum.
- Só a organização principal expulsa. A outra organização (a ordem que
  descobre que seu membro adicional é, no principal, da polícia) não reage.
- O prazo do julgamento é fixo por tabela; não varia com o cargo do traidor
  nem com o dano causado.

## 8. Trocar de organização principal

**Fala do usuário (literal):** "Also main faction could be something more meta,
most people will have this faction they work. But like a cop, they could go
full bandit if they choose and become main in a criminal faction." Em
português: a principal é, para a maioria, onde a pessoa trabalha; mas um
policial pode virar bandido de vez e passar a ter a organização criminosa como
principal.

**Regra (leitura do coordenador, a confirmar).**

- Com `Allegiance.defect_margin` declarado, quem é pelo menos essa margem mais
  leal a outra de suas organizações do que à principal sai por conta própria e
  faz da outra a principal.
- Quem ficou **sem** organização principal (por exemplo, expulso) faz de uma
  filiação **aberta** a sua principal.
- Em ambos os casos: desligamento registrado, a filiação adicional é encerrada
  (fica no histórico), a entrada na nova principal usa o comando existente de
  ingresso, e a lealdade à nova principal passa a ser a que a pessoa tinha pela
  filiação. Ato `defected`. Quem está detido não troca.

**Lacunas (observadas no código):**

- A leitura fala em "character says who acts on it", mas a troca por margem não
  tem filtro de caráter: quem passa da margem sai.
- Uma filiação secreta que vira principal torna-se pública de fato (o ingresso
  é um registro comum), sem um ato `reported` nem reação dos antigos colegas.
- Um expulso cuja única outra filiação é secreta fica sem organização.

## 9. O guarda virado enquanto refém, e os infiltrados

**Decisão do usuário (literal, do item sobre o caráter do refém):** "Could be
abducted to work for criminals inside the guard/police and some kind of fifth
column". Em português: o refém pode ser levado a trabalhar para os criminosos
dentro da guarda ou polícia, como uma quinta-coluna.

**Regra, `Turned`** (`who`, `after_ticks`, `loyalty`, `main_cut`): um guarda
dentro da faixa de caráter `who`, mantido refém por `after_ticks` por um captor
que pertence a uma organização, é devolvido pertencendo **em segredo** a ela,
com `loyalty` por ela e `main_cut` a menos pela própria. Linha
`hostage_turned`, com a organização. Segundo a leitura do coordenador: "The
guard 'turned' while a hostage is this: a secret membership in the captor's
organization."

**Regra, `Insiders`** (`blind`, `chance_bonus`): um guarda que pertence também
à organização de um preso e é **mais leal a ela do que à sua** ajuda os
membros dela: eles fogem com chance `chance_bonus` maior e, com `blind`, as
revistas que cabem a esse guarda não acham nada deles. Cada vez que isso
transparece (havia de fato algo a achar), os colegas confiam menos no
infiltrado, pela regra do § 5.

**Escolhas do coordenador, não confirmadas:** todos os números; o guarda só é
virado por um captor ainda em liberdade e de organização diferente da do
carcereiro.

**Lacunas:** o infiltrado só age na cadeia. Fora dela (patrulha, investigação,
contratos) nenhuma regra lê a filiação secreta. A Parte B § 16 trata disso.

## 10. Quem controla uma organização por dentro: `controller_of`

**Fala do usuário (literal):** "Also this could allow that a bigger faction is
secretly being controlled by an smaller inner faction, like stonemasons or
secret bizarre cult." Em português: uma facção maior pode ser controlada em
segredo por uma facção interna menor, como uma loja de pedreiros ou um culto
secreto e estranho.

**Regra construída.** `World::controller_of(organização)` devolve a organização
que a controla por dentro: aquela a que **mais da metade** dos ocupantes vivos
de cargo (que tenham a organização como principal) também pertencem **e** à
qual são mais leais do que à própria. Sem ocupantes, ou sem tal organização,
devolve nada.

**Nada lê isso ainda.** É uma consulta pura; nenhuma regra do núcleo ou do
runtime muda de comportamento por causa dela, e nenhum evento a registra. Todo
o § 16 é proposta.

**Escolha do coordenador, não confirmada:** o critério "mais da metade dos
ocupantes de cargo".

**Pontos a observar (do código):**

- A consulta **não exige que a filiação seja secreta**. A leitura no plano diz
  "secretly belong"; o código conta também filiações abertas.
- Cada cargo vale um voto, sem peso: três escrivães contam mais que um
  comandante.
- Um ocupante com duas outras filiações mais fortes que a principal conta para
  as duas; se duas organizações passarem da metade, vence a de menor id.
- O teste de `controller_of` foi escrito junto com o código e não foi visto
  falhar antes (ledger).

## 11. Fundar uma organização

**Decisão do usuário (literal):** "New gangs can form". Em português: novas
quadrilhas podem se formar.

**Regra do núcleo.** `World::found_organization` (`FoundInput`: identificador,
tick, fonte, prova, nome, fundadores): pelo menos **dois** vivos que **não
pertencem a lugar nenhum** fundam uma organização governada em conselho, e
passam a ser seus membros naquele tick. Há recibo (`FoundReceipt`, consultável
por `foundings()`); repetir exatamente o mesmo pedido devolve o primeiro
recibo, e um pedido diferente com o mesmo identificador é conflito. O host já
decidiu quem pode e por quê; o núcleo só cria e guarda.

**Regra do runtime (na cadeia).** `Gangs.joins` (`GangJoin`): um preso sem
organização entra na que tem mais membros presos com ele, por caráter ou depois
de ter sido atacado. `Gangs.forms` (`GangForm`): tantos sem organização, dentro
da faixa de caráter, presos juntos, fundam uma. Linhas `joined_gang` e
`gang_formed`. As filiações são reais e continuam depois da soltura.

**Escolhas do coordenador, não confirmadas:** o nome da nova organização;
governo em conselho com quórum um; "atacado" conta qualquer agressão
registrada, inclusive de um oficial.

**Lacunas:**

- Ninguém sai da quadrilha depois de solto (o plano previa isso, por caráter).
- A fundação só acontece na cadeia e só entre quem não pertence a nada. Um
  grupo que sai de uma organização para fundar outra é a Parte B.
- (Observado no código.) `found_organization` não consulta nenhuma política de
  mundo sobre se fundar é permitido; essa decisão fica toda com o host. O
  FDE-04 § 10 exige que a configuração `fixed` rejeite criação autônoma de
  facção; hoje isso só é respeitado se o cenário não declarar `Gangs.forms`.
- O teste do núcleo foi escrito junto com o código e não foi visto falhar.

---

# Parte B — PROPOSTO (A11, não construído)

**Pedido do usuário (literal):** "A thing I just thought, in worlds where new
factions are spawned and where it doesnt, perceived allegiance/loyalty could be
used to spawn new factions or takeover existing ones. Can we discuss this with
some interactive questions so we do this addendum that behaves like real and
create some cool emergent behaviour?" Em português: em mundos onde novas
facções surgem e em mundos onde não surgem, a lealdade percebida pode servir
para criar facções ou tomar as existentes, de modo realista e com
comportamento emergente.

O plano registra: "Not built yet." Tudo abaixo é proposta. Para cada mecanismo
este adendo indica quatro coisas: **fatos observáveis** que a regra leria,
**configuração declarada** de que precisaria, **atos registrados** que
produziria e **como um membro desconfiado poderia perceber**. Nomes de atos e
de campos são sugestões, não contratos. Nenhum número é proposto.

**Nota sobre nomes:** o plano usa o rótulo "A11" duas vezes (servidão legal,
de 2026-12-05, e cisões e tomadas, de 2026-12-14). Aqui "A11" é sempre o
segundo.

## 12. Princípios da proposta

1. **Ler fatos, não medidores inventados.** Cada causa se apoia em algo que já
   está no mundo: `Relations.loyalty`, `Relations.seen`, atos
   `regime_allegiance`, recibos de desligamento, casos de justiça, residência,
   cargos. O FDE-04 § 7 já proíbe "realizar cisão apenas porque um limite
   numérico caiu".
2. **Reusar as transformações do núcleo.** `Institutions` já tem `split`,
   `merge`, `form`, `dissolve` e `create_internal_group`, com pré-condições de
   apoio, capacidade, liderança elegível e seleção de pessoas, cargos, ativos e
   contratos. A proposta é o host decidir **quando** pedir e **quem** entra; o
   núcleo continua validando e recusando.
3. **O host ordena; o núcleo valida.** Quem lidera, quem acompanha e como se
   desempata são resolvidos no host e chegam ao núcleo já ordenados.
4. **Recusa é resultado.** Se a transformação não couber, registra-se a recusa
   ou o rebaixamento com causa (`TransformationDenied`,
   `TransformationDowngraded`, FDE-04 § 7) e a crise interna permanece.
5. **Cada regra liga e desliga por cenário**, com versão. Leitura do
   coordenador, a confirmar: "The four causes of a breakaway are each a
   declared rule that can be on or off, and a fifth is distance".

## 13. As cinco causas de uma cisão

**Decisão do usuário (literal):** "Shared low loyalty, Purged or suspected
together, A figure to follow, A grievance on record,  When a group spends a
considerate amount of time without contact and physically away from original
group leadership. They could merge together again if no major grievances occur
and they come into terms (a good leader convinces merging)."

Em português, as cinco causas: lealdade baixa em comum; expurgados ou suspeitos
juntos; uma figura a seguir; uma queixa registrada; e um grupo que passa tempo
considerável sem contato e fisicamente longe da liderança original. E a volta:
podem fundir-se de novo se não houver queixa grave e chegarem a um acordo, com
um bom líder convencendo.

Uma causa sozinha produz um **grupo candidato**. A cisão de fato ainda depende
das condições do FDE-04 § 7 (liderança elegível, base de membros, recursos,
apoio, local).

### 13.1 Lealdade baixa em comum

- **Fatos lidos:** `Relations.loyalty` dos membros vivos de uma organização;
  quem trabalha ao lado de quem (hoje, `fellows`; ver pergunta P4).
- **Configuração:** o nível abaixo do qual a lealdade conta como baixa; o
  tamanho mínimo do grupo; por quantos períodos seguidos.
- **Atos:** `discontent_shared` (organização, pessoas, desde quando).
- **Como perceber:** a lealdade verdadeira é privada. Um observador só vê
  conduta (faltas, recusas, saídas). A proposta é que a regra só produza
  efeito visível quando há conduta registrada; do contrário o motor estaria
  dando telepatia aos personagens.
- **Depende de:** uma regra que mova a lealdade verdadeira (lacuna do § 4).
  Sem ela esta causa nunca dispara.

### 13.2 Expurgados ou suspeitos juntos

- **Fatos lidos:** atos `expelled` e `found_out` próximos no tempo na mesma
  organização; `Relations.seen` baixo sobre várias pessoas pelos mesmos
  observadores; casos `treason:*`.
- **Configuração:** janela de ticks; mínimo de pessoas; se conta só expulsão
  ou também suspeita.
- **Atos:** `purged_together` (organização de origem, pessoas, janela).
- **Como perceber:** já é público. Expulsões e julgamentos estão no registro.
- **Nota:** a suspeita não precisa ser verdadeira. Este é o caminho pelo qual
  uma desconfiança falsa cria um inimigo real (§ 19, exemplo 1).

### 13.3 Uma figura a seguir

- **Fatos lidos:** uma pessoa viva dentro de uma faixa de caráter declarada
  (um `LeaderGate`, como em `Silence.who`); o que os outros fazem dela
  (`Relations.regard`); se ocupa ou ocupou cargo; a elegibilidade de líder que
  `SplitRequest` já exige.
- **Configuração:** a faixa de caráter; a estima mínima; quantos a seguem.
- **Atos:** `figure_followed` (figura, seguidores).
- **Como perceber:** a estima por alguém não é secreta por natureza; a
  sugestão é tratá-la como observável por quem trabalha ao lado.
- **Nota:** a figura pode estar morta ou presa. O FDE-04 § 6 lembra que "um
  líder morto pode virar símbolo". Fica como pergunta (P9).

### 13.4 Uma queixa registrada

- **Fatos lidos:** somente registro. Salário devido e não pago, caso de justiça
  contra membros, agressão de um oficial contra um membro, expulsão de um
  colega, absolvição depois de suspensão. Todos já existem como recibos, casos
  ou obrigações.
- **Configuração:** quais tipos de registro contam como queixa; quais são
  "graves" (isso decide a refusão, § 14); por quanto tempo uma queixa pesa.
- **Atos:** `grievance_held` (pessoa, contra quem, o registro que a causou).
- **Como perceber:** o registro é auditável; a queixa aponta para ele.
- **Nota:** é a causa mais segura para o determinismo, porque nada é sorteado.

### 13.5 Tempo longe da liderança

- **Fatos lidos:** onde os membros residem ou estão destacados; onde estão os
  ocupantes de cargo; há quantos ticks não há contato.
- **Configuração:** o que conta como "longe" e como "contato" (pergunta P5); o
  prazo; quanto a lealdade cai por período. Leitura do coordenador, a
  confirmar: "members who live away from where their office holders are, for a
  declared time, drift (their loyalty falls each period)".
- **Atos:** `drifted` (pessoas, local, períodos sem contato).
- **Como perceber:** a ausência de contato é visível dos dois lados.
- **Fronteira:** o núcleo não exige mapa. A distância deve ser um fato de
  localização já canônico (residência, destacamento) ou uma observação que o
  host entrega; o núcleo não calcula geometria.

### 13.6 Da causa à cisão

Proposta de fluxo, em ordem fixa:

1. As regras ligadas produzem grupos candidatos e seus atos.
2. O host escolhe o líder (figura, se houver; senão, regra de desempate
   declarada) e monta a seleção de pessoas, cargos, ativos e recursos.
3. Onde o mundo permite fundar, pede `split` ao núcleo. Onde não permite,
   segue o § 17.
4. O núcleo aceita ou recusa. A recusa é registrada e o grupo continua como
   crise interna.

**Atos:** `broke_away` (origem, nova organização, líder, pessoas, causas) ou
`breakaway_denied` (causa da recusa).

## 14. Refusão

- **Fatos lidos:** existe uma organização que saiu de outra; as queixas
  registradas entre as duas desde a saída; quem ocupa cargo em cada lado.
- **Configuração:** quais queixas são graves; a faixa de caráter do "bom
  líder"; o tempo mínimo desde a cisão. Leitura do coordenador, a confirmar:
  "A breakaway that left without a major grievance on record may merge back
  when a leader within declared bounds of character holds office on either
  side."
- **Atos:** `merge_proposed`, `merged_back` (via `merge` do núcleo) ou
  `merge_refused` com causa.
- **Como perceber:** é um ato aberto das duas organizações.
- **Em aberto:** o que acontece com cargos duplicados, ativos, contratos e
  dívidas (pergunta P7).

## 15. Caminhos de tomada

**Decisão do usuário (literal):** "Quiet capture of offices, Coup, Recruiting
from within, Open merger at the end". Em português: captura silenciosa de
cargos, golpe, recrutamento por dentro e fusão aberta no final.

**Leitura do coordenador, a confirmar:** "Takeover runs in this order where
each is declared: recruiting from within, quiet capture of offices, a coup
where capture fails, an open merger once in control."

O alvo é a organização maior; o grupo interno é a menor (a loja, o culto, a
quadrilha). `controller_of` (§ 10) é a medida de quando a captura está feita.

### 15.1 Recrutar por dentro

- **Fatos lidos:** membros do alvo com lealdade baixa, queixa registrada ou
  estima por um recrutador; quem trabalha ao lado de um membro do grupo.
- **Configuração:** quem recruta (faixa de caráter); quem é recrutável; a
  chance por período; a lealdade inicial da nova filiação secreta.
- **Atos:** `recruited` (recrutador, recrutado, organização). A filiação nasce
  por `affiliate` com `secret: true`.
- **Como perceber:** uma abordagem recusada é um fato que o abordado sabe.
  Sugestão: registrar a recusa como conhecimento (`learn_affiliation` sobre o
  recrutador), o que abre denúncia e silenciamento pelas regras do § 6.

### 15.2 Captura silenciosa de cargos

- **Fatos lidos:** cargos vagos ou com mandato a terminar; quem nomeia; quais
  candidatos elegíveis são do grupo.
- **Configuração:** se quem nomeia e é do grupo favorece os seus; com que
  chance; se um candidato melhor é preterido.
- **Atos:** `office_captured` (cargo, nomeado, quem nomeou). A nomeação em si
  usa as regras de cargo existentes e deixa o registro normal.
- **Como perceber:** a sequência de nomeações é pública. Um membro desconfiado
  pode notar que um candidato elegível melhor foi preterido, ou que os últimos
  nomeados têm a mesma origem. Sugestão: cada preterição registrada vale como
  ato suspeito do § 5 sobre quem nomeou.
- **Invariante:** a captura não cria cargo nem remove titular; elegibilidade,
  suspensão e sucessão do FDE-04 § 3 continuam valendo.

> Adição (2026-12-17, A14 passo 8): um ocupante de cargo que é da mesma
> organização de fora, e mais leal a ela, não impede a captura por saber quem
> o candidato é. Guarda o segredo, porque é também o seu.

### 15.3 Golpe

- **Fatos lidos:** `controller_of` ainda não aponta o grupo; a captura parou
  (sem vagas, ou o grupo foi parcialmente descoberto); membros do grupo com
  capacidade de coerção; os ocupantes de cargo que não são do grupo.
- **Configuração:** se o golpe é permitido no cenário; a faixa de caráter de
  quem o tenta; o apoio mínimo; o que decide o resultado.
- **Atos:** `coup_attempted`, depois `coup_succeeded` ou `coup_failed`, com as
  remoções, detenções ou agressões como registros próprios.
- **Como perceber:** um golpe é aberto por definição. O que pode ser percebido
  antes é a preparação: recrutamento de quem tem armas, nomeações em série.
- **Em aberto:** quem julga um golpe fracassado, e quem julga os depostos de um
  golpe vitorioso (pergunta P2).

### 15.4 Fusão aberta no final

- **Fatos lidos:** `controller_of(alvo)` aponta o grupo há um prazo declarado.
- **Configuração:** o prazo; se a fusão é permitida; qual nome e governo ficam.
- **Atos:** as filiações secretas viram abertas (`disclose_affiliation`),
  depois `merged_openly` via `merge` do núcleo.
- **Como perceber:** é pública. O interesse está na reação: membros leais ao
  alvo antigo passam a ter uma queixa registrada (§ 13.4), o que pode produzir
  uma cisão em sentido contrário.
- **Atenção:** se o par for proibido (§ 7), a abertura dispara expulsões pelas
  regras já construídas, a menos que os próprios expulsadores sejam do grupo.
  Essa ordem precisa ser decidida (pergunta P8).

## 16. O que uma organização controlada em segredo faz

**Decisão do usuário (literal):** "Its relations follow the controller, Its
money and goods leak, Its justice is bent, Its appointments are theirs" e
"Secretly favor contracts, hires and goods, influence judge sentences and
police forces (relief some minor crimes and help hiding, holding or destroying
evidence or records)".

Em português: as relações dela seguem o controlador; dinheiro e bens vazam; a
justiça é torcida; as nomeações são deles. E, em segredo: favorecer contratos,
contratações e bens; influenciar sentenças e forças policiais, aliviando
pequenos crimes e ajudando a esconder, reter ou destruir provas e registros.

**Leitura do coordenador, a confirmar:** "A controlled organization's bent
justice, leaked goods, favoured contracts and hires, and held or destroyed
records are real acts on the world's record, so a suspicious member can find
them."

**Princípio proposto:** `controller_of` não dá ordens. Cada desvio é o ato de
**uma pessoa** que ocupa um cargo com competência para aquilo e é mais leal ao
controlador. Sem pessoa competente, não há desvio. Isso mantém a regra do
FDE-04 § 1: o desejo de quem manda não vira ação executada automaticamente.

| Desvio | Fatos lidos | Configuração | Ato registrado | Como perceber |
|---|---|---|---|---|
| Relações seguem o controlador | relações do controlador com terceiros; quem decide relações no alvo | se liga; quanto aproxima por período | `relation_bent` (alvo, terceiro, quem decidiu) | a relação muda sem causa registrada entre as duas organizações |
| Dinheiro e bens vazam | contas e estoques do alvo; quem autoriza despesa | parcela máxima por período; para qual conta | transferência real com origem, destino e autorizador | conferência de contas: saída sem contrapartida de serviço |
| Justiça torcida | casos em que o réu é do controlador; quem julga ou executa | quais faltas são "menores"; quanto alivia | decisão do caso, com o julgador | sentenças de um mesmo julgador sistematicamente mais leves para um grupo |
| Nomeações são deles | ver § 15.2 | ver § 15.2 | `office_captured` | ver § 15.2 |
| Contratos e contratações favorecidos | propostas concorrentes; quem contrata | se pretere oferta melhor | o contrato, com a oferta preterida anotada | o preterido sabe que tinha oferta melhor |
| Provas e registros retidos ou destruídos | provas de um caso; registros de crédito ou do tribunal; quem os guarda | se pode reter, por quanto tempo; se pode destruir | `record_held` ou `record_destroyed`, com o guardião | um caso que caduca por falta de prova que existia |

Cuidados:

- **Nada é criado nem some sem registro.** O que vaza é transferência real e
  conservada; não há estoque sintético nem dupla contagem.
- **"Destruído" é um estado, não um apagamento.** O histórico canônico é
  preservado; o que muda é que as regras do mundo deixam de poder usar aquele
  registro. O plano já tem um item para registros de crédito perdidos (A10) e
  uma decisão do usuário de que o motim danifica registros do tribunal (este
  adendo não conferiu o que disso está construído); a proposta é reusar o
  mesmo estado, não inventar outro.
- **Cada desvio conta como ato suspeito** (§ 5) sobre quem o praticou, visto
  por quem trabalha ao lado. É assim que a tomada pode ser descoberta de baixo
  para cima enquanto a liderança, capturada, não vê nada.
- **O infiltrado da cadeia já é um caso disto** (`Insiders`, § 9). A proposta
  generaliza o mesmo formato: pessoa competente, lealdade maior a outra
  organização, ato real, suspeita dos colegas.

## 17. Mundos onde não se pode fundar facção

**Decisão do usuário (literal):** "Inner groups and takeover (Recommended)".
O plano resume: os desleais formam um grupo interno dentro da organização, que
trabalha para tomá-la, ou desertam juntos para uma organização existente que
os aceite; o cenário declara qual é permitido.

**Leitura do coordenador, a confirmar:** "Whether a world lets new factions be
founded is declared by the scenario; where it does not, the same pressure makes
an inner group or a defection."

Correspondência proposta com o FDE-04 § 7:

| Política | O que a pressão do § 13 produz |
|---|---|
| `dynamic` | cisão de fato (§ 13.6), se as condições couberem |
| `internal_only` | grupo interno que segue os caminhos do § 15, ou deserção conjunta |
| `fixed` | nenhuma organização nem grupo novo; resta deserção conjunta, se declarada, ou crise interna |

A linha `fixed` é uma inferência deste adendo a partir do código
(`create_internal_group` recusa organização em `LifecycleMode::Fixed`); o
usuário não a decidiu.

### 17.1 Grupo interno

- **Fatos lidos:** o grupo candidato do § 13; `lifecycle_mode` da organização.
- **Configuração:** se o mundo permite grupos internos; apoio mínimo.
- **Atos:** `inner_group_formed` (organização, grupo, pessoas, causas).
- **Como perceber:** depende de o grupo ser secreto ou não, o que hoje não
  existe (ver abaixo).
- **Problema de representação:** o núcleo já tem `InternalGroup`
  (`internal_groups` em `crates/fde-core/src/institutions.rs`): id, nome,
  organização-mãe, membros, histórico. Não tem lealdade, segredo nem "quem
  sabe". `controller_of` lê **organizações**, não grupos internos. Como ligar
  as duas coisas é a pergunta P3.

> **Construído (2026-12-17, A14, passo 7.4), pela resposta "Both, with a
> bridge":** o grupo interno do núcleo fica como registro visível e
> `World::bridge_internal_group` o liga a uma organização oculta, sem membros
> nem cargos, à qual os do grupo pertencem em segredo. Lealdade, recrutamento,
> captura de cargos, golpe e controle leem essa organização, como leem qualquer
> outra. No runtime é `breakaway.inner`: numa organização `internal_only`, quem
> teria rompido forma o grupo, se quem decide por ela permitir
> (`inner_group_formed`, `inner_group_denied`). O grupo é aberto; o que ele
> pretende é que é secreto.

### 17.2 Deserção conjunta

- **Fatos lidos:** o grupo candidato; organizações existentes cuja relação com
  o grupo ou com a origem as faça aceitar; pares proibidos.
- **Configuração:** se é permitida; o que faz uma organização aceitar.
- **Atos:** um `defected` por pessoa (a regra do § 8 já existe) mais um ato de
  grupo `defected_together` que os liga.
- **Como perceber:** é aberta; saídas e ingressos têm recibo.
- **Efeito em cadeia:** a organização que recebe ganha membros que os antigos
  colegas consideravam pouco leais; a origem ganha uma queixa registrada.

## 18. Perguntas em aberto

São decisões do usuário. Nenhuma está respondida neste adendo.

- **P1 — Limiares e quem os declara.** Quais números existem (nível de
  lealdade baixa, tamanho de grupo, janela, prazo de afastamento, queda por
  período) e onde são declarados: na tabela do regime, por organização, ou por
  tipo de organização? Uma organização pode ter regra diferente da do mundo?
- **P2 — O golpe e o tribunal.** Um golpe fracassado é julgado pelo tribunal
  que ele tentou derrubar? E se os juízes forem do grupo? Um golpe vitorioso
  julga os depostos, anistia-se, ou os atos ficam registrados sem processo?
  Hoje a traição vai ao tribunal da primeira tabela de recuperação (§ 7), uma
  escolha não confirmada.
- **P3 — O que é um grupo interno no núcleo.** `internal_groups` já existe.
  As opções vistas: (a) estender `InternalGroup` com segredo, lealdade e quem
  sabe; (b) representar o grupo interno como uma organização comum com
  filiações secretas, que é o que `controller_of` já lê; (c) manter os dois e
  definir a ponte. A opção (b) parece contrariar um mundo `internal_only`, em
  que não se criam organizações.
- **P4 — Quem "trabalha ao lado".** Hoje é binário (com ou sem cargo). A fala
  do usuário sugere graus de hierarquia. Entram lugar de trabalho, bloco,
  turno, cadeia de comando?
- **P5 — Distância e contato.** O que conta como longe da liderança sem exigir
  mapa do núcleo? Uma visita, uma carta ou um pagamento contam como contato?
- **P6 — Critério de controle.** "Mais da metade dos ocupantes de cargo" está
  certo? Cargos devem ter peso? A filiação precisa ser secreta para contar?
  Uma organização pode ser controlada por duas?
- **P7 — Refusão: cargos e bens.** Na volta, quem fica com cargos duplicados?
  Ativos, contratos e dívidas da organização dissidente voltam inteiros? Quem
  saiu recupera o cargo que tinha? O histórico das duas é preservado como?
- **P8 — Determinismo e desempate.** Ordem das regras num mesmo tick; o que
  acontece quando duas causas apontam grupos que se sobrepõem; quem lidera em
  empate; quando dois grupos disputam o mesmo alvo. A sugestão é sempre menor
  id e ordem declarada, resolvidos no host, mas precisa ser decidido e
  versionado.
- **P9 — A figura ausente.** Uma figura morta, presa ou exilada pode ser
  seguida? Se sim, quem lidera de fato?
- **P10 — O que move a lealdade verdadeira.** Sem isso, metade das causas do
  § 13 não dispara. Salário atrasado, punição, promoção, tempo de serviço?
- **P11 — A suspeita se recupera?** Hoje só cai. Um suspeito inocentado volta
  a ser visto como leal? Em quanto tempo?
- **P12 — Quanto a interface mostra.** O replay mostra a lealdade verdadeira e
  as filiações secretas (visão de auditoria) ou só o que os personagens sabem?
  As duas visões, selecionáveis? Hoje os atos de `regime_allegiance` não
  aparecem em lugar nenhum.
- **P13 — Membros da organização secreta se conhecem?** Ver lacuna do § 3.
- **P14 — Protegidos e externos.** Personagens protegidos pelo host (o jogador,
  figuras de enredo) podem ser recrutados, expurgados ou depostos? Pelo
  AGENTS.md essa política é do host; falta dizer qual é.
- **P15 — Confirmações pendentes da Parte A.** As escolhas marcadas "não
  confirmada" nos §§ 2, 5, 7, 8, 9, 10 e 11.

### 18.1 Respostas de 2026-12-16

As perguntas P1, P4, P8, P11, P13 e P14 foram respondidas pelo usuário em
2026-12-16. As respostas literais estão no plano
(`docs/plans/2026-12-02-arrears-and-debt-recovery.md`, seção "A14"). Em
resumo:

- **P1:** os números são declarados no mundo, por tipo de organização e por
  organização individual.
- **P4:** trabalha ao lado quem é da mesma organização e está no mesmo lugar
  (o mesmo bloco, na prisão); quem ocupa um cargo também observa quem
  responde ao seu cargo, onde quer que esteja.
- **P8:** ordem fixa das regras; entre pessoas, primeiro quem tem mais
  prestígio (lealdade ao seu lado, depois mais tempo de filiação), e o menor
  id só por último.
- **P11:** a suspeita se recupera: de imediato para quem sabe de uma
  absolvição, e aos poucos a cada período sem nada novo.
- **P13:** membros secretos só se conhecem por quem os trouxe (recrutador e
  recrutado, quem enviou e o infiltrado); um golpe revela os conspiradores
  uns aos outros.
- **P14:** o host lista os protegidos e, para cada um, os atos vedados; um
  ato vedado não acontece e fica registrado como vedado.

Atualização de 2026-12-17: P4, P8 e P13 foram construídas no passo 4 do A14;
P1, P11 e P14, no passo 5. Nenhum mundo do laboratório declara ainda as do
passo 5. O parágrafo seguinte vale para a data em que foi escrito.

Nenhuma delas está construída quando esta seção é escrita; o que o código
faz hoje continua sendo o descrito nas seções anteriores. No mesmo dia o
usuário decidiu ainda: gangues fundadas na prisão têm um líder e um
lugar-tenente a mais a cada três membros; a lealdade recomeça quando a
organização principal muda e a antiga fica no registro; a capacidade do
tribunal depende de quem investiga (por cargo, com rapidez pela perícia), e
um caso retido deixa os outros andarem; e a cadeia completa será mostrada
num mundo novo, feito para isso.

> **Construído em 2026-12-16 (passo 4 da A14):** P4, P8 e P13. P4: ao lado
> está quem é da mesma organização e mora no mesmo lugar (na prisão, quem está
> no mesmo bloco), mais quem ocupa o cargo a que a pessoa responde, onde quer
> que esteja; um cargo pode dizer a qual outro responde (`answers_to`), e sem
> isso responde ao que governa. P8: entre pessoas decide o prestígio (lealdade
> ao lado em questão, depois tempo de filiação, e o id só por último); entre
> organizações continua o menor id. Quem bate ou mata por lealdade tem de estar
> onde a vítima está. P13: recrutador e recrutado, e quem enviou e o
> infiltrado, sabem um do outro; dois membros secretos que não se conheciam
> descobrem-se quando um tenta recrutar o outro (`recognized`); quem é da
> outra organização também não denuncia. Vale a partir da versão 3 do
> pipeline, usada por todo mundo que declara `allegiance`.

## 19. Cadeias emergentes

Três exemplos em prosa. Não fixam números. Cada trecho indica se usa regra
**construída** (Parte A) ou **proposta** (Parte B).

### 19.1 A suspeita falsa que cria um inimigo real

Numa guarda, um preso foge duas vezes do mesmo bloco. Um guarda daquele bloco é
de fato infiltrado de uma quadrilha, e as revistas dele não acham nada;
*(construída)* cada vez que isso transparece, os colegas sem cargo passam a
vê-lo como menos leal. *(Proposta)* Se a regra de suspeita se estender a quem
divide o turno, três guardas leais do mesmo bloco caem junto na estima dos
colegas. *(Proposta, § 13.2)* A guarda os afasta de uma só vez. Nenhum deles
tinha outra filiação; agora têm uma queixa registrada em comum e foram
expurgados juntos. *(Proposta, § 13.6 ou § 17.2)* Num mundo que permite
fundar, eles fundam uma milícia; num mundo que não permite, entram juntos na
quadrilha que a guarda achava que já serviam. O infiltrado verdadeiro continua
no posto, e a liderança, que nunca desconfiou, não viu nada disso acontecer.

### 19.2 A loja que herda a ordem

Uma ordem antiga nomeia seus oficiais por indicação do mestre. Uma loja
secreta tem dois membros entre eles. *(Proposta, § 15.1)* Eles recrutam, um a
um, colegas com queixa registrada por soldo atrasado. *(Proposta, § 15.2)* A
cada vaga, o oficial que nomeia e é da loja prefere um dos seus. *(Construída,
§ 10)* Num certo tick, mais da metade dos ocupantes de cargo é mais leal à
loja do que à ordem, e `controller_of` passa a apontar a loja. *(Proposta,
§ 16)* O tesoureiro começa a pagar caro a um fornecedor da loja; um escrivão
segura a prova de um caso contra um irmão. *(Construída, §§ 5 e 6)* Um
soldado sem cargo estranha, olha de perto e descobre a filiação do tesoureiro.
Ele tem um prazo para contar. *(Construída, § 6)* Se o tesoureiro for do tipo
que mata, o soldado aparece morto e o segredo dura; se não, a denúncia abre o
segredo, mas *(proposta)* quem recebe a denúncia também é da loja. *(Proposta,
§ 15.4)* Passado o prazo declarado, a loja se revela e propõe a fusão. Os que
ficaram leais à ordem antiga têm agora a sua própria queixa.

### 19.3 O destacamento esquecido

Uma polícia mantém um posto longe da sede. *(Proposta, § 13.5)* Sem visitas
nem pagamento em dia por um prazo longo, a lealdade do posto cai a cada
período. *(Proposta, § 13.3)* O sargento do posto, disciplinado e estimado, é
a figura que os outros seguem. *(Proposta, § 13.6)* Num mundo que permite, o
posto se separa levando o que tem ali; o núcleo confere apoio, capacidade e
recursos e pode recusar. *(Proposta, § 14)* Não houve expurgo nem agressão:
nenhuma queixa grave ficou registrada. Quando a sede troca de comandante por
alguém dentro da faixa de caráter declarada, a refusão é proposta e aceita.
Agora mude um fato: antes da troca, a sede manda prender o sargento.
*(Construída)* Há um caso de justiça registrado; *(proposta)* ele é uma queixa
grave, e a mesma refusão passa a ser recusada. A diferença entre as duas
histórias é um único registro.

## 20. Situação do código e limites deste adendo

> **Acréscimo de 2026-12-14 (A12), construído depois da Parte A.** As
> respostas do usuário estão no plano, em "A12 — what the allegiance rules
> left open".
>
> - **A outra organização responde** a um agente exposto pelos termos que
>   declara para quem a serve em segredo (`Allegiance.terms`, por
>   organização): `TakeIn` (recebe abertamente; é o padrão sem termos),
>   `Drop` (larga o agente queimado), `Retaliate` (fere quem expôs),
>   `Silence` (tenta calar o próprio agente). Atos `dropped`, `retaliated`,
>   `silenced_by_own`.
> - **Punição da organização traída** (`Allegiance.punish`): surra por
>   membros (`beaten`), marcado para morrer (`marked`, `mark_killed`), um
>   preço a pagar (`price_paid`, `price_unpaid`) e a família também (`kin`).
>   As marcas ficam em `death_marks`, no estado do regime.
> - **Sem expulsão**, a exposição custa confiança: `Allegiance.distrust`
>   (`distrusted`).
> - **Enquanto é segredo**, a escolha é do agente (`Allegiance.divided`):
>   luta para manter o disfarce, ao custo de lealdade à outra, ou se segura
>   (`held_back`), ou poupa.
> - **O que os outros pensam é esquecido** quando alguém muda de lado.
> - **Caminhos para duas organizações:** comando do anfitrião `plant_agent`;
>   dentro da prisão, `Gangs.second` (`Second`: entrar por escolha própria,
>   em segredo ou abertamente — abertamente é mais difícil, `open_chance`, e
>   custa a confiança dos companheiros, `open_cost`) e `Second.recruit`
>   (`Recruit`: abordado por um rival; aceita em segredo, `recruited`, ou
>   denuncia, `approach_reported`); e `Allegiance.plant` (`Plant`: o líder
>   manda um membro leal para dentro de uma organização hostil; ato
>   `planted`).
>
> **Lacunas do A12:** gangues fundadas em tempo de execução não têm como
> receber termos, e não há padrão "organização criminosa pune" — os termos
> são só por organização declarada; o preço não é uma dívida no livro nem
> entra na escada de cobrança; a retaliação não aumenta a hostilidade
> registrada; a denúncia de uma abordagem só é registrada, sem consequência
> para quem abordou; o mundo de servidão não declara `second`, `recruit`,
> `plant`, `terms`, `punish` nem `divided`; os atos de `regime_allegiance`
> não estão no arquivo gravado nem no painel.

> **Acréscimo de 2026-12-14 (A13), que fecha as lacunas do A12.** As
> respostas do usuário estão no plano, em "A13 — closing the gaps of A12 and
> of the jail".
>
> - **Organização sem termos declarados responde pelo tipo, e o líder decide
>   dentro dele** (`Allegiance.kinds`: `Kinds { crime, of_crime, of_others }`,
>   cada lado um `Allowed { answers, punish, punishes }`). Organização de
>   crime é a fundada dentro de uma prisão ou a nomeada em `crime`; as outras
>   são do outro tipo. Vale a primeira resposta permitida cuja faixa de
>   caráter o líder satisfaz; sem nenhuma, recebe o agente abertamente.
>   Termos declarados por organização continuam valendo primeiro.
> - **O preço é uma dívida de verdade**, no livro, devida à organização, com
>   juros e índice como qualquer dívida (`Price.interest`, `Price.index`), e
>   **cobrada pelos próprios membros**, nunca pelo tribunal: a cada período
>   levam o que a pessoa tem (`price_part`, `price_paid`); vencido o prazo,
>   `price_unpaid` e a punição. Decisão da coordenação, não perguntada: o
>   núcleo não tem cobrança criada sem o devedor fora de imposto ou ofensa,
>   então a dívida é lançada em nome do devedor.
> - **Depois de uma exposição:** retaliar ou calar o próprio agente aumenta a
>   hostilidade entre as duas organizações, nos dois sentidos
>   (`Allegiance.feud`: `Feud { retaliation, cools }`); o que subiu fica no
>   estado do regime (`feuds`) e esfria com o tempo sem fato novo
>   (`Cooling { every, by }`, ato `cooled`). Quem denuncia uma abordagem é
>   visto como mais leal, a organização dele guarda mais contra a do
>   recrutador, um dos seus bate no recrutador (`recruiter_beaten`) e a
>   prisão o isola (`recruiter_isolated`), tudo em `Recruit.reported`.
> - **Quem foi mandado pelo líder não "muda de lado" de volta** por ser mais
>   leal a quem o mandou, enquanto a outra filiação for segredo.
> - **O mundo de servidão declara tudo isso** (`kinds`, `divided`, `plant`,
>   `feud`, `Gangs.second` com `recruit` e `reported`), além de arma e saque
>   (adendo da prisão). Lá as gangues não têm conta e por isso não cobram
>   preço: só as outras organizações cobram.
> - **O arquivo gravado guarda os eventos `regime_allegiance`** e o painel
>   mostra a lista em palavras e "Who knows what": escolhida uma pessoa, o
>   que ela sabe das outras naquele quadro (filiações abertas, as secretas
>   que descobriu, e, marcadas como não sabidas, as que não descobriu) e
>   quão leal ela acha cada uma, ao lado do valor registrado.
> - **`controller_of`** passou a ler quem exerce os cargos agora (titular
>   suspenso não conta, quem o cobre conta); com duas organizações que
>   qualificam, vale a que tem mais lealdade somada, e empate não dá
>   controlador. Decisão da coordenação antes do A11.
>
> **O que continua em aberto:** uma pessoa tem um único acerto de contas por
> vez (uma segunda organização substituiria o primeiro); a dívida do preço
> não é baixada quando a pessoa é morta; nenhuma regra cobre arma em motim
> ou contra guardas; a Parte B (rupturas, refusão, tomadas, organização
> controlada) segue sem código.

> **Acréscimo de 2026-12-15 (A11, primeiras fatias).** As respostas do
> usuário estão no plano, em "A11 — answers before building". Construído e
> testado no runtime (`crates/fde-runtime/src/regime/allegiance.rs`):
>
> - **O que move a lealdade verdadeira** (`Allegiance.moves`): salário
>   vencido devido pela organização, suspensão de cargo, expulsão de um
>   colega, e falta de notícia dela (morar onde mora um ocupante de cargo e
>   receber algo de uma conta dela contam como notícia). Ato
>   `loyalty_moved`. Responde P10 em parte.
> - **As cinco causas de cisão** (`Allegiance.breakaway`): lealdade baixa,
>   falta de notícia, queixa (salário vencido), suspeitos, expurgados
>   juntos e figura a seguir, viva ou morta. Onde o mundo funda, saem e
>   fundam (`broke_away`); onde não funda, desertam juntos para a
>   organização mais hostil à de origem (`defected_together`).
>   Correção (2026-12-15): só de uma organização `dynamic` os próprios
>   membros fundam outra (FDE-04 § 7). De uma `fixed` ou `internal_only` a
>   fundação é negada e fica registrada uma vez (`breakaway_denied`), e o
>   grupo deserta junto onde isso foi declarado. Quem já foi expulso e não
>   pertence a nenhuma funda livremente.
> - **Refusão** (`Breakaway.remerge`): com alguém dentro da faixa de caráter
>   em cargo de um dos lados, sem salário vencido pendente e, se declarado,
>   sem expulsão na origem (`merged_back`). O regime guarda cada cisão.
> - **Recrutar por dentro** (`Takeover.recruit`): `recruited` ou
>   `approach_refused`.
> - **Captura silenciosa de cargos** (`Takeover.capture`, 2026-12-15): a cada
>   período, numa organização com vaga em cargo, o infiltrado dentro da
>   faixa de caráter, mais leal à outra organização e não conhecido como tal
>   por quem exerce cargo, é nomeado (`office_captured`). O núcleo ganhou a
>   operação `record_appointment` (nomeação para vaga, com recibo e
>   reexecução junto das saídas). A regra não preenche vaga com gente da
>   própria organização. `Moves.promoted` e `Moves.passed_over`: o nomeado
>   ganha lealdade e os sem cargo com igual ou mais tempo de casa perdem.
> - **Golpe** (`Takeover.coup`, 2026-12-15): uma vez por organização, onde
>   não há vaga (ou a captura não foi declarada), os membros livres mais
>   leais a outra organização, em número mínimo e com alguém dentro da
>   faixa para liderar, tentam tomá-la. Vencem se forem a parcela declarada
>   dos membros livres: cada titular que não é deles é deposto e um deles
>   assume (`coup_succeeded`; o núcleo ganhou `record_deposition`). Se não,
>   são postos para fora (`coup_failed`). Resposta P2, como decidido: julga
>   quem tem o tribunal. Tribunal deles: julga os depostos, se declarado, e
>   não julga os seus. Tribunal alheio: julga os conspiradores, salvo
>   anistia após vitória. Uma organização tomada por golpe vitorioso não
>   expulsa os que a tomaram (ordem da P8, escolha minha).
>   *(Correção: a regra vale só para a organização tomada por golpe
>   vitorioso, em favor de quem a tomou.)*
> - **Fusão aberta** (`Takeover.merger`, 2026-12-15): a organização que
>   outra controla por dentro há `after_ticks` sem interrupção é fundida
>   nela, uma vez, pelo `merge_organizations` do núcleo, com autorização
>   separada de cada lado, cada uma pela governança própria. Na tomada,
>   pede quem exerce cargo e é da outra; onde a governança vota, todo
>   membro livre vota: sim se for mais leal à outra. Na outra, pede o líder
>   e os membros votam sim (escolha minha). O que eram em segredo fica
>   aberto e termina, porque passam a ser membros. Os que eram da outra
>   sentem por ela o que já sentiam; os demais, `rest_loyalty`. Onde o
>   núcleo recusa (organização `fixed`, sem capacidade operacional, voto
>   perdido), fica o registro `merger_denied` com o motivo, uma vez. O
>   regime guarda `holds`: quem controla o quê e desde quando. No núcleo, a
>   validação de nomeações e deposições passou a seguir o cargo até a
>   organização onde ele está depois da fusão.
>
> **Diferenças em relação à proposta dos §§ 13 a 17:** a cisão é saída mais
> fundação, sem levar bens nem cargos, e não o `split` negociado do núcleo
> (que uma organização `fixed` recusa); "juntos" é morar no mesmo lugar; o
> líder da nova organização é só o que o ato diz, porque ela nasce sem
> cargo; a refusão devolve as pessoas e deixa a organização fundada sem
> membros, porque o `merge` do núcleo exige organizações dinâmicas com
> capacidade operacional; lealdade baixa conta sem conduta registrada.
>
> - **O que faz a organização controlada** (`Allegiance.controlled`,
>   2026-12-15), três dos seis desvios do § 16. Cada um é o ato de uma
>   pessoa: quem exerce o cargo de governo (hierarquia) ou o primeiro que
>   exerce algum cargo, livre e mais leal ao controlador; sem ela, nada
>   acontece. Cada ato é suspeito: quem trabalha ao lado passa a vê-la como
>   menos leal (`suspicion`).
>   - **Vazamento** (`leak`): a cada período, uma parcela do que cada conta
>     tem disponível vai para uma conta do controlador no mesmo lugar.
>     Transferência real e conservada (`leaked`).
>   - **Justiça torcida** (`justice`): num tribunal controlado, julgando
>     alguém do controlador, decidido uma vez na abertura do caso (`bent`):
>     pena menor para as faltas declaradas menores (`sentence_bent`), prova
>     retida por um prazo (`record_held`; desde 2026-12-17, passo 6 da A14,
>     o caso espera sem ocupar ninguém e os outros seguem), ou prova destruída
>     (`record_destroyed`): ela fica no registro como prova que não pode ser
>     usada (o estado `accessible: false` que o núcleo já tinha) e o caso
>     caduca (`lapsed_unproven`). Nada é apagado.
>   - **Relações seguem o controlador** (`relations`): a hostilidade para
>     com terceiros anda um passo por período em direção à do controlador
>     (`relation_bent`). Só a hostilidade: o núcleo não tem operação para
>     confiança, dependência ou cooperação legal.
>   - As nomeações já eram a captura (`office_captured`).
>
> **Não construído (em 2026-12-15, depois dos desvios acima):** contratos e
> contratações favorecidos (não há propostas concorrentes no regime para
> preterir); polícia que alivia ou ajuda a esconder; visita e remessa como
> notícia; grupo interno com a ponte, que pede mudança de contrato no
> núcleo (fundar organização de quem continua membro de outra). Nenhum
> mundo declara estas regras ainda.
>
> **Construído depois (2026-12-17, A14, passo 7.1):** visita e remessa como
> notícia. Visita (`away.visit`): ter estado no mesmo lugar que alguém que
> exerce um cargo da organização dentro do prazo, não importa quem foi até
> quem. Remessa (`away.delivery`): uma remessa de uma conta da organização
> que chegou à conta da pessoa ou a um depósito da organização no lugar onde
> ela mora. Carta ou mensagem continua sem existir no núcleo.
>
> **Construído depois (2026-12-17, A14, passo 7.2):** contratos e
> contratações favorecidos (`controlled.favours`, ato `favoured`). Nas
> contratações, os do controlador são chamados primeiro onde o empregador
> paga um número limitado de trabalhos. Nos contratos, a oferta do
> controlador é escolhida antes das outras para a mesma mercadoria no mesmo
> lugar, mesmo mais cara. O ato nomeia quem foi preterido, e conta como
> suspeito sobre quem decidiu.
>
> **Construído depois (2026-12-17, A14, passo 7.3):** polícia que alivia ou
> ajuda a esconder (`controlled.police`, atos `relieved` e `hidden`). Onde
> quem executa as ordens do tribunal é controlado, uma falta menor declarada
> de alguém do controlador não chega ao tribunal, e um condenado do
> controlador não é levado nem procurado. Quem já está preso não é solto.

- A Parte A descreve o código do commit `7144950` do ramo `g07-integration`,
  lido e não executado: nenhum teste foi rodado para escrever este arquivo.
- A rodada que construiu a Parte A está marcada "in progress" no ledger e não
  passou por aceite.
- A Parte B não tem código, teste nem critério de aceite. Os nomes de atos são
  sugestões.
- As pré-condições exatas de `split` e `merge` no núcleo não foram conferidas
  linha a linha; a Parte B supõe apenas que existem e que recusam quando não
  cabem.

## Referências

- [FDE-03 — NPCs, necessidades e autonomia](../FDE_Documentacao_v0.2/docs/03_npcs_necessidades_autonomia.md), §§ 1, 2 e 5.
- [FDE-04 — Facções e governança](../FDE_Documentacao_v0.2/docs/04_faccoes_governanca_ciclo_de_vida.md), §§ 1, 3, 6, 7, 8 e 10.
- [Plano de inadimplência e recuperação](plans/2026-12-02-arrears-and-debt-recovery.md), seções "Decisions of 2026-12-14, second round" e "A11 — breakaways and takeovers".
- [Ledger do estágio 2](progress/stage2-ledger.md), entrada "2026-12-14 — arrears, sixth round (in progress)".
- [Adendo de financiamento e regimes](adendo-financiamento-instituicoes-regimes.md), para o formato e a separação entre nomear, financiar e julgar.
