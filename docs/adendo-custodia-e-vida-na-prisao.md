# Adendo — Custódia e vida na prisão

**Estado:** regras de domínio decididas pelo usuário entre 2026-12-12 e
2026-12-14. As seções 3 a 17 descrevem o que está implementado no código desta
revisão (`7144950`), com os tipos de configuração e os atos registrados; a
seção 18 lista o que foi decidido e ainda não está implementado. Este arquivo
complementa, sem modificar, a documentação original, em especial
`FDE_Documentacao_v0.2/docs/06_justica_policia_conflitos.md`. Não é prova de
aceite de nenhum gate: o registro de testes e verificações está em
[`progress/stage2-ledger.md`](progress/stage2-ledger.md), nas entradas de
2026-12-12 em diante, e as respostas literais do usuário estão em
[`plans/2026-12-02-arrears-and-debt-recovery.md`](plans/2026-12-02-arrears-and-debt-recovery.md),
nas seções "Decisions of 2026-12-12/13/14". Não descreve legislação real nem
recomenda um modelo de prisão: são mecanismos configuráveis para sociedades
fictícias.

**Origem das regras:** o pedido do usuário citou jogos do gênero como
inspiração. As regras aqui são mecânicas genéricas do gênero, declaradas por
tabela; nenhum nome, conteúdo ou aparência de qualquer jogo é copiado.

**Escolhas não confirmadas:** onde o texto diz "escolha da coordenação, não
confirmada", trata-se de uma decisão tomada durante a implementação e marcada
assim no ledger; o usuário ainda não a confirmou. Todos os números usados nos
cenários estão nessa condição.

## 1. Motivação e fronteiras

A documentação original trata a custódia como uma ordem com prazo: alguém é
julgado, detido pelo executor e solto ao fim. O usuário pediu que a prisão
passasse a ter comportamento: "About flight, enprisonment should be expanded to
have such behaviours such as flight, resistance or bad behaviours".

O que este adendo acrescenta fica no runtime, na tabela de recuperação do
regime (`RecoveryProfile.conduct`), e não no core:

- o core continua registrando fatos: quem está detido, ordens, casos,
  agressões (`World::assault`), o que uma pessoa pensa de outra
  (`World::regard`), filiações e obrigações;
- o regime decide, a partir da configuração e do caráter registrado de cada
  pessoa, quem resiste, foge, trabalha ou briga, e registra cada decisão como
  um ato;
- cada sorteio usa a semente da execução, a pessoa e o tick. A mesma semente
  produz o mesmo resultado; não há tempo de relógio nem aleatoriedade externa.

## 2. Configuração, invariantes e registro

**Todo número é configuração de cenário.** Prazos, chances, limites, níveis de
hostilidade, salários e proporções pertencem à tabela versionada do regime e
são alterados pelo comando auditado `set_regime`. Uma regra não declarada está
desligada: a tabela que nada diz mantém a custódia simples de antes.

**Invariantes não são configuráveis.** A configuração é validada e recusada
quando sai dos limites; ela não pode, por exemplo:

- deter a mesma pessoa duas vezes ao mesmo tempo (uma segunda sentença espera
  a primeira);
- reduzir por boa conduta, ouvir para condicional ou pôr para trabalhar quem
  está em custódia perpétua;
- cobrar por uma fuga duas vezes (tempo fixo e julgamento juntos são
  recusados);
- declarar túnel sem declarar contrabando ("ninguém cava sem ferramenta");
- declarar briga de gangue com intervalo e sem dano, ou o contrário;
- usar chances acima de 100, caráter fora de -100 a 100, ou prazos acima do
  teto de ticks.

**Quem é afetado por uma regra.** Quase toda regra tem um campo `who`
(`LeaderGate`): um traço registrado da pessoa (`risk_aversion`, `altruism`,
`discipline`, `opportunism`) e limites `at_least`/`at_most`. A regra vale para
quem está dentro dos limites.

**Onde ficam os registros.** Cada regra emite linhas de ato (campo `act`) nos
eventos do regime que a visão de dívidas lê, com o caso, o tick e a pessoa. O
estado salvo do regime guarda, por caso aberto, um `CustodyRecord` (fugas,
tentativas falhas, incidentes, ferramenta, achados, solitária, brigas,
trabalho, audiência de condicional), e ainda `jails` (por carcereiro),
`captives` (guardas reféns), `paroles` e `escapers`. Tudo isso entra no hash de
estado.

## 3. Fuga e recaptura

**Regra.** Quem está dentro dos limites de `Escape.who` sai depois de
`after_ticks` detido, no máximo `at_most` vezes por sentença; depois disso
desiste e cumpre. O tempo fora não conta como cumprido. Onde a tabela declara
`recaptured_after`, o executor traz a pessoa de volta depois desse tempo fora,
sob uma nova ordem; sem isso ninguém vai atrás, a pessoa fica foragida e o caso
fica aberto.

**Quanto custa.** Decisão do usuário: "Declared per table" e "Only one applies
(Recommended)". A tabela declara uma das duas coisas:

- `Escape.added_ticks`: cada fuga alonga a custódia; ou
- `Escape.tried`: cada fuga é julgada como caso próprio (alegação
  `escape_from_custody`, caso `escape:<caso>:<n>`) e, com culpa, a pessoa
  cumpre esse tempo depois da primeira custódia.

Fugas repetidas valem "Yes, up to the table's limit (Recommended)": cada uma é
julgada em caso próprio, e pode-se fugir também da custódia de uma fuga. Quem
esgotou o limite entra em `escapers`; decisão "Repeat escapers too": a facção
pode declarar que desconsidera essas pessoas, e seu tribunal as mantém em
custódia perpétua onde a tabela tem esse passo. O tribunal de ofensas segue as
mesmas regras ("Yes, same rules (Recommended)").

**Servidão.** A fuga de uma servidão ordenada pelo tribunal tem regra própria
(`Flight`, `Pursuit`): alegação `flight_from_servitude`, caso
`flight:<id>:<tick>`. Quem um tribunal detém não foge da servidão nem é
devolvido a ela.

**Atos.** `escaped`, `recaptured`, e os atos do caso de fuga (`opened`,
`hearing`, `convicted`, `detained`, `released`, `closed`).

**Lacunas conhecidas.** Com `at_most` acima de 1 e `tried` juntos, a busca da
ordem de cada caso foi coberta só pelo teste de duas fugas. Um registro de
custódia anterior a essa versão não guarda a ordem e é casado como antes.

## 4. Resistência como sorteio

**Regra.** Decisão do usuário: "Draw, may get away (Recommended)". Quem está
dentro de `Resistance.who` resiste a ser levado. Sem `draw`, a resistência
sempre atrasa: o executor só leva a pessoa `delay_ticks` depois e a custódia
fica `added_ticks` mais longa. Com `draw` (`ResistDraw`):

- a chance de escapar é `chance` por cento, menos `per_officer` para cada
  membro do executor apto a levá-la;
- se escapa, não é levada durante `delay_ticks` e depois tenta-se de novo, no
  máximo `tries` vezes; o tempo fora é somado à custódia;
- se falha, é levada na hora, com o prazo mais longo, e pode ser ferida
  conforme `injury` (`Hurt`: `severity`, `heal_ticks`).

O ferimento é uma agressão do agente contra a pessoa, registrada no core. Por
isso conta depois como motivo de rancor contra aquele agente (seção 9).

**Atos.** `resisted`, `got_away`, `hurt_resisting`.

**Lacuna conhecida.** O agente a quem o ferimento é atribuído é escolhido em
rodízio entre os aptos (escolha da coordenação, não confirmada).

## 5. Má conduta e boa conduta

**Má conduta.** Quem está dentro de `Misconduct.who` comete um incidente a
cada `every_ticks` detido, no máximo `at_most` por custódia; cada um alonga a
custódia em `added_ticks`.

**Boa conduta.** Decisão do usuário: "Yes, declared per table (Recommended)".
`GoodConduct { who, off_ppm }`: quem está dentro dos limites e não tem nada no
registro da custódia é solto mais cedo, por essa fração do prazo (em partes por
milhão). No código, "nada no registro" quer dizer: nenhum incidente, nenhuma
fuga, nenhuma solitária, nenhum achado, nenhuma briga e nenhuma recusa de
trabalho. Nunca vale para custódia perpétua.

**Atos.** `misconduct`. A soltura antecipada aparece como `released` em um
tick anterior ao fim do prazo; não há ato próprio para a boa conduta.

**Lacunas conhecidas.** Má conduta e boa conduta não entram no cálculo de
chance e risco da seção 6 (escolha da coordenação, não confirmada).

## 6. Cálculo próprio, tentativa de fuga como sorteio e fuga em massa

**Direção dada pelo usuário:** "Keep, tunable in replay, but we can keep in
kind that this will depend also on NPC personality and perceived chance and
risks. 300 people inprisoned by one guard might just flee or submit the guard."
Depois: "Numbers and perceived risk" e "Seeded draw (Recommended)".

**Quem tenta.** Com `Conduct.reckoning` (`Reckoning`), quem está fora dos
limites de caráter ainda assim resiste ou tenta fugir quando a chance que
percebe basta:

- chance percebida: `base_chance` mais `chance_per_step` para cada `per_guard`
  pessoas detidas por guarda (membro vivo, livre e apto do executor);
- limiar: `dare_at`, mais `per_punishment_tick` por tick que a tabela
  acrescenta como punição, mais `caution` na proporção da aversão ao risco da
  própria pessoa.

Ferramenta, companheiros de organização e um guarda infiltrado aumentam essa
chance (seções 11, 17 e 10).

**Se consegue.** A tentativa individual é um sorteio da semente na chance
dada pelos números. Uma tentativa falha conta contra o limite de fugas da
tabela e acrescenta `failed_ticks` à custódia.

**Fuga em massa.** Com `breakout_at` ou mais pessoas detidas por guarda, todos
os que ainda podem fugir saem de uma vez, sem sorteio e sem esperar o tempo
de fuga.

**Atos.** `escape_failed`, `escaped`.

**Escolhas da coordenação, não confirmadas.** A fórmula é linear em passos
inteiros; o sorteio vale para toda tentativa em tabela com `reckoning`, também
para quem tenta por caráter; cada tipo de sorteio usa um sal próprio sobre a
semente.

## 7. Violência contra guardas e seu julgamento

**Regra.** Resposta do usuário sobre o que acontece com os guardas numa fuga
em massa: "All there are possible, it will depend on several factores but the
urge to escape may prevail. If the guard and the prisioner had some severe bad
relation, this is the moment the escapee has to settle things."

`Reckoning.violence` (`Violence`) declara:

- a maioria apenas corre;
- com `injure_at` detidos por guarda, a multidão fere todo guarda apto, com
  `severity` por `heal_ticks`; com `kill_at`, mata;
- quaisquer que sejam os números, quem tem rancor contra um guarda faz a ele o
  que `grudge` diz (`GrudgeHarm`: `injure` ou `kill`);
- um guarda ferido não guarda ninguém até sarar.

Cada ataque passa por `World::assault` e fica no diário de agressões do core
(`AssaultHarm`: `Injure`, `Kill`, ou `Seize` para quem é levado à força sem
dano físico).

**Julgamento.** Decisão do usuário: "Tried as its own case (Recommended)". Com
`Violence.tried`, cada ataque a um guarda vira um caso próprio
(`assault:<sequência>`, alegação `assault_on_a_guard`) assim que o agressor
está detido de novo: por ferimento, cumpre esse tempo a mais; por morte ou por
levar um guarda, custódia perpétua onde a tabela tem esse passo, e esse tempo
onde não tem. Sem `tried`, o ataque não é julgado.

**Atos.** `guard_injured`, `guard_killed`, `guard_seized`, e os atos do caso
de agressão.

**Lacuna conhecida.** O julgamento só começa quando o agressor volta a ser
detido; quem nunca é recapturado nunca é julgado por isso.

## 8. Rancor: o que uma pessoa pensa de outra

**Regra.** Perguntado de onde vem um rancor pessoal (atos registrados, uma
pontuação por par, ou ambos), o usuário respondeu: "Both".

- O core guarda, por pessoa, confiança e hostilidade (0 a 100) em relação a
  outra (`Relations.regard`, `World::regard`, `World::shift_regard`).
- A tabela declara `Conduct.grudges` (`Grudges`): quanto cada ato de um agente
  soma à hostilidade do preso contra ele (`taken_in`, `brought_back`,
  `punished`, `attacked`), quanto ela cai a cada período do regime (`fades`) e
  a partir de que nível é rancor (`at`).

No código, há rancor contra um guarda em qualquer destes casos: a organização
da pessoa e a do carcereiro são hostis entre si; o guarda tem uma agressão
registrada contra a pessoa; ou a hostilidade da pessoa contra o guarda chegou a
`at`.

**Atos.** O rancor não tem ato próprio; aparece pelos seus efeitos
(`guard_injured`, `guard_killed`, `hostage_harmed`, `hostage_killed`).

**Lacuna conhecida.** O agente que recebe a hostilidade por "levar", "trazer
de volta" ou "punir" é escolhido em rodízio entre os aptos (escolha da
coordenação, não confirmada).

## 9. Guardas reféns

**Regra.** Perguntado sobre o destino de um guarda levado (solto na recaptura,
solto após um tempo, trocado por um preço, destino conforme o rancor), o
usuário respondeu: "All four possibilities could happen".

`Violence.hostage` (`GuardHostage`): numa fuga em massa, quem está dentro de
`who` e ainda não tem refém leva o primeiro guarda que a multidão deixa em paz.
Enquanto isso o guarda não guarda ninguém, e quem persegue o captor precisa de
`slows_pursuit` ticks a mais. O registro fica em `captives` (`Captive`).

**Os finais.**

| Final | Condição | Ato |
|---|---|---|
| Solto na recaptura | o captor é detido de novo | `hostage_freed`, motivo `recaptured` |
| Solto por tempo | passaram `free_after` ticks | `hostage_freed`, motivo `let_go` |
| Resgate pago | a organização do captor pede `Ransom.amount` de `Ransom.resource` ao carcereiro; pago entre contas das duas no mesmo local | `ransom_asked`, depois `hostage_freed`, motivo `ransomed` |
| Resgate não pago | passaram `Ransom.within_ticks` sem pagamento: o guarda é ferido | `hostage_harmed`, motivo `unpaid` |
| Captor com rancor | no momento em que soltaria o guarda, faz o que `grudge` diz | `hostage_harmed` ou `hostage_killed`, motivo `grudge` |
| Captor morto | o captor morre | `hostage_freed`, motivo `captor_dead` |

Levar um guarda é registrado como agressão do tipo `Seize` e é julgado como a
seção 7 descreve.

**Lacunas conhecidas.** Só há pedido de resgate quando o captor pertence a
uma organização. Onde a multidão fere ou mata os guardas (inclusive em todo
motim), ninguém é levado refém. O resgate é pedido à organização do próprio
guarda (escolha da coordenação, não confirmada).

## 10. O caráter do próprio refém

**Regra.** Resposta do usuário: "May escape, May fight back, Holds a grudge
after, May refuse to return,  Could be abducted to work for criminals inside
the guard/police and some kind of fifth column".

`GuardHostage.own` (`HostageOwn`) declara o que o guarda faz por caráter:

- **Escapa** (`OwnEscape`): o guarda dentro de `who` escapa por sorteio a cada
  período, `chance` em cem, `per_period` a mais por período detido. Ato
  `hostage_escaped`.
- **Reage** (`OwnFight`): o guarda dentro de `who` luta com o captor uma vez;
  com `chance` em cem o captor é ferido e o guarda fica livre, senão o guarda é
  ferido (`hurt`). Ato `hostage_fought`, com `won`.
- **Ressentimento** (`resents`): a hostilidade que o guarda libertado passa a
  ter contra o captor.
- **Tratamento mais duro** (`Harder`): quem volta a ser detido enquanto serve
  ao carcereiro um guarda com hostilidade `at` ou mais contra ele fica
  `added_ticks` a mais e, onde `solitary_ticks` não é zero, vai para a
  solitária por esse tempo. Uma vez por caso. Ato `treated_harder`.
- **Deixa o serviço** (`Leaves`): o guarda dentro de `who`, detido por pelo
  menos `held_at_least` ticks, sai da organização do carcereiro ao ficar
  livre. Ato `guard_left`.
- **É virado** (`Turned`): o guarda dentro de `who`, detido `after_ticks` por
  um captor que pertence a uma organização, é devolvido como membro secreto
  dela, com `loyalty` por ela e `main_cut` a menos pela sua. Ato
  `hostage_turned`.

**O guarda infiltrado.** `Inside.insiders` (`Insiders`): um guarda que também
pertence à organização de um preso, e é mais leal a ela, ajuda seus membros:
eles têm `chance_bonus` a mais de escapar e, com `blind`, as revistas não acham
nada deles. Cada vez que isso se mostra, os colegas confiam menos no
infiltrado. Como alguém é descoberto, denunciado, silenciado ou expulso é regra
do regime para pessoas de várias organizações (`RegimeConfig.allegiance`),
fora do escopo deste adendo.

**Escolhas da coordenação, não confirmadas.** O guarda luta uma única vez; só
é virado por um captor ainda foragido e de organização diferente da do
carcereiro; todos os números. A leitura de "fifth column" como filiação
secreta está marcada no plano como leitura a confirmar.

**Lacunas conhecidas.** O teste dessa fatia foi escrito antes do código, mas
não foi observado falhando em uma asserção (não compilava até o código
existir). Os atos de `regime_allegiance` ainda não aparecem em nenhuma tela.

## 11. Contrabando e revistas

**Regra.** `Inside.contraband` (`Contraband`): quem está dentro de `who` e
detido há `after_ticks` consegue uma ferramenta. Com ela, a chance que a pessoa
calcula sobe `chance_bonus`. Os agentes revistam em todo tick múltiplo de
`search_every`; a ferramenta é achada por sorteio em `find_chance` por cento,
é tomada, e a custódia fica `added_ticks` mais longa. Depois de um achado, a
contagem de tempo recomeça.

**Atos.** `contraband` (conseguiu), `contraband_found`.

**Lacunas conhecidas.** O contrabando é um só tipo de coisa, não um bem com
dono. Não há cela, bloco nem pátio, então a revista é de todos ao mesmo tempo.
Ver a seção 18 para o que foi decidido a respeito.

## 12. Solitária

**Regra.** `Inside.solitary` (`Solitary`): `ticks` de solitária depois dos
tipos de problema declarados (`for_misconduct`, `for_failed_escape`,
`for_contraband`). Na solitária ninguém tenta nada, cava, trabalha, briga,
participa de fuga em massa nem conta na multidão. Ter passado por lá não é boa
conduta. Uma briga de gangue conta como má conduta para esse fim.

**Ato.** `solitary`.

**Lacuna conhecida.** A solitária não é um lugar com capacidade própria.

## 13. Trabalho na prisão

**Regra.** Pedido do usuário: "Prison work pays the debt". `Inside.work`
(`PrisonWork`): quem está detido por prazo, por causa de uma dívida, trabalha.
A cada período do regime, a organização dona da conta `employer` paga `wage`
na carteira do preso, e `share_ppm` disso vai para a dívida. Quem está dentro
de `refuses` não trabalha, e recusar não é boa conduta.

**Atos.** `worked` (com `wage` e `paid`), `work_refused`.

**Escolha da coordenação, não confirmada.** O trabalho é só para prazo por
dívida (inclusive a custódia por fugir de uma servidão), nunca para custódia
perpétua.

**Lacunas conhecidas.** O trabalho não produz bens: é um salário de uma conta
declarada. Se a conta não tem saldo, o período não é pago e conta como
bloqueado.

## 14. Agitação e motins

**Regra.** `Inside.unrest` (`Unrest`), por prisão. A cada período do regime a
agitação sobe `per_over` por pessoa detida além de `per_guard` por agente apto
e `per_hungry` por pessoa detida com saciedade abaixo de `hungry_below`, e cai
`calm`. Cada punição soma `per_punishment`. Em `riot_at` a prisão se amotina:
todo agente apto é ferido, onde a tabela declara violência; todos os detidos
que ainda podem fugir saem; e a agitação recomeça do zero. O estado fica em
`Jail` (`unrest`, `riot_at`, `riots`).

**Ato.** `riot`, seguido dos `escaped` e `guard_injured` que ele causa.

**Escolhas da coordenação, não confirmadas.** O motim fere os agentes
quaisquer que sejam os números de `injure_at`; solta apenas quem ainda pode
fugir.

**Lacuna conhecida.** O motim não destrói nada (seção 18).

## 15. Túneis

**Regra.** `Inside.tunnel` (`Tunnel`): quem tem ferramenta cava. Depois de
`dig_ticks` cavando, sai sem sorteio, e até `with` outros detidos ali que
ainda podem fugir vão junto. Uma revista acha um túnel em andamento por sorteio
em `find_chance`; achado, a escavação volta a zero e a ferramenta é tomada.

**Atos.** `tunnelled` (quem cavou), `followed` (quem saiu atrás),
`tunnel_found`.

**Escolhas da coordenação, não confirmadas.** Ninguém cava no período em que
conseguiu a ferramenta; uma saída deixada por outra pessoa fica aberta por um
período do regime (`Jail.openings`); só o túnel conta vagas.

## 16. Classes de segurança, condicional e revogação

**Classes** (`SecurityClass`, lida por `Runtime::security_class`):

| Classe | Quem |
|---|---|
| `high` | fuga ou tentativa, agressão registrada, ou custódia perpétua |
| `normal` | incidente, achado, briga, solitária ou trabalho recusado |
| `low` | nada no registro |

`Inside.security` (`Security`) diz o que a classe significa: alguém de alta
segurança conta como `high_counts` pessoas entre os detidos por agente, e
trabalho e condicional valem para as classes até `work_up_to` e
`parole_up_to`.

**Condicional** (`Inside.parole`, `Parole { after_ppm }`): depois dessa fração
do prazo o tribunal ouve o preso uma vez. Sem nada no registro da custódia,
sai mais cedo. Até a data em que o prazo terminaria, está em condicional
(`ParoleRecord`).

**Revogação.** Um novo caso contra a pessoa (`new_case`), um roubo
(`robbery`) ou uma agressão (`assault`) registrados depois da concessão a
trazem de volta pelo resto do prazo. Esse resto é um caso próprio
(`parole:<caso>`, alegação `parole_broken`).

**Atos.** `paroled`, `parole_denied`, `parole_revoked` (com `why` e `rest`),
`parole_ended`.

**Escolhas da coordenação, não confirmadas.** A classe é lida do registro das
custódias em andamento mais qualquer agressão registrada; a condicional é
ouvida uma só vez e negada por qualquer coisa no registro.

**Lacuna conhecida.** A condicional não tem condições além de novos casos e
ofensas.

## 17. Gangues na prisão

**Apoio.** `Inside.gangs` (`Gangs`): membros de uma mesma organização detidos
juntos se apoiam. Cada outro membro soma `chance_per_member` à chance
calculada, até `max_bonus`; quando um escapa, os outros que ainda podem fugir
vão junto (a saída fica aberta só para membros).

**Brigas.** Membros de organizações hostis entre si brigam a cada
`fight_every` ticks: o atacado é ferido conforme `fight` (`Hurt`) e a custódia
do agressor fica `added_ticks` mais longa. Ato `fight` (com `against`).

**Entrar.** Decisão do usuário: "New gangs can form". `Gangs.joins`
(`GangJoin`): quem não pertence a nenhuma organização entra na que tem mais
membros detidos com ele, desde que ela tenha `at_least` ali; por estar dentro
de `who` ou, com `attacked`, depois de ter sido atacado desde que foi levado.
Ato `joined_gang`.

**Fundar.** `Gangs.forms` (`GangForm`): `at_least` pessoas dentro de `who`,
sem organização, detidas juntas, fundam uma organização própria
(`World::found_organization`, com recibo). Ato `gang_formed` (com
`founders`).

As duas filiações são reais e continuam depois da soltura.

**Escolhas da coordenação, não confirmadas.** O nome da nova organização; ela
é governada em conselho com quórum de um; "atacado" conta qualquer agressão
registrada desde a detenção, inclusive a de um agente; uma saída aberta por
uma gangue vale só para seus membros.

**Lacunas conhecidas.** Ninguém deixa uma gangue depois da soltura. Sem blocos
nem rotina, brigas e contato entre membros acontecem entre todos os detidos de
um mesmo carcereiro.

## 18. Decisões de 2026-12-14: situação

> Atualizado em 2026-12-14, depois da rodada que construiu estes itens. A
> versão anterior desta seção os listava como "decidido, ainda não
> implementado nesta revisão".

| Tema | Decisão do usuário | Estado |
|---|---|---|
| Blocos e rotina do dia | "Blocks and a day routine (Recommended)" | implementado: `Inside.places` (`Places`: blocos com capacidade, bloco de solitária, `Routine` do dia com horas de pátio e de trabalho). Brigas, contato de gangue e recrutamento só entre quem se encontra; solitária cheia gera `solitary_full`; lugares destruídos somam à lotação. |
| Contrabando como bem contrabandeado | "Real goods, smuggled (Recommended)" | implementado em parte: `Contraband.goods` (`Smuggling`: ferramenta e suborno como recurso e quantidade). Quem traz: guarda infiltrado, membros livres das organizações do preso, gente da mesma casa. Achado vai para a conta da prisão; suborno fica com o oficial. Arma: ver o acréscimo A13 abaixo. |
| Produção na oficina | "Real production (Recommended)" | implementado: `PrisonWork.workshop` (`Workshop`: receita, quantidade, trabalho). Sem insumos ou sem oficina, `work_idle`; o que se produz fica na conta da prisão. |
| Danos de um motim | "The jail's goods, The jail's capacity, Court records, People inside" | implementado: `Unrest.damage` (`RiotDamage`): bens destruídos, lugares destruídos e consertados (`repaired`), registros do tribunal queimados, feridos e mortos. Bens levados pelos amotinados: ver o acréscimo A13 abaixo. |
| Segundo arquivo de replay gravado | "Add a second file (Recommended)" | implementado: `replay-servitude.json`, escolhido com `?replay=servitude` (ver `docs/replay-recorded-file.md`). Pelo servidor, essa execução não mostra túnel até o tick 240. O arquivo `replay-lab.json` **foi regenerado** (mesma execução, duas chaves novas e vazias por quadro em `regime_state`), apesar do pedido de deixá-lo intocado. |
| Ajuste do cenário | "Tune until each shows (Recommended)" | implementado para **uma** semente: o teste `one_run_of_the_servitude_kind_shows_each_rule_of_its_jail` (semente 42, 16 pessoas, casas de 3, 240 ticks) afirma cada grupo de regras. Outras sementes testadas deixam de mostrar alguma regra. |
| Gangues novas | "New gangs can form" | implementado: `GangForm.rival` torna a gangue fundada dentro hostil às fundadas dentro antes dela (núcleo: `FoundInput.rivals`). |

> **Acréscimo de 2026-12-14 (A13).**
>
> - **Arma é contrabando** (`Smuggling.weapon`: `Weapon { good, harm,
>   kill_chance, escape_bonus, added_ticks }`): entra como a ferramenta,
>   trazida por quem tem uma onde fica a conta da prisão. Quem a tem fere
>   mais numa briga de gangues e pode matar (`fight` com `killed`), tem mais
>   chance na própria tentativa de fuga, cumpre mais tempo se uma revista a
>   acha (`weapon_found`, e a arma vai para a conta da prisão), perde-a para
>   quem o vence numa briga (`weapon_taken`) e a entrega a um companheiro
>   antes de sair (`weapon_passed`). O que a custódia diz que alguém tem é
>   conferido com o que a pessoa guarda: ferramenta ou arma gasta, tomada ou
>   sumida deixa de ser dela.
> - **Os amotinados ficam com parte do que o motim tira** da conta da
>   prisão (`RiotDamage.looted_ppm`): vai para o que cada um guarda ali
>   (`riot_looted`, um por vez, em rodízio a cada motim), fica anotado no
>   estado da prisão (`loot`) e uma revista devolve (`loot_found`). Nada é
>   criado nem some: o resto continua sendo destruído.
> - **Oficina que não pode pagar não produz** (`work_unpaid`).
> - **Um motim queima os registros dos tribunais cujas sentenças são
>   cumpridas ali**, não os de quem administra a prisão.
>
> **Lacunas:** a arma não tem efeito em motim, contra guardas ou ao tomar um
> refém.

Os números do mundo de servidão mudaram para que a execução mostre as regras
(por exemplo custódia de 16 ticks, revista a cada 4, motim a partir de 40). A
oficina desse mundo usa uma receita sem insumos, e as horas de trabalho da
rotina não são declaradas nele. Nada disso foi confirmado pelo usuário.

## 19. O que este adendo não faz

- Não altera a documentação original nem os contratos do core.
- Não fixa números: os valores usados no mundo de servidão são escolhas da
  coordenação, não confirmadas.
- Não descreve as regras de pessoas de várias organizações, de rupturas e de
  tomadas de controle (adendo A11 do plano), que têm registro próprio.
- Não afirma aceite: conclusão de uma fatia não é aceite da coordenação nem do
  usuário.
