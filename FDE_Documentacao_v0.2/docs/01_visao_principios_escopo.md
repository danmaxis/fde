# FDE-01 — Visão de produto, princípios e limites

> **Escopo principal:** visão de produto e domínio FDE. **Não define** o mapa como obrigatório. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **Projeto:** Faction Dynamics Engine (FDE) · **Versão documental:** 0.1 · **Estado:** especificação inicial · **Data:** 21/10/2026  
> **Natureza:** definição de produto. Decisões são propostas de design, não funcionalidades já implementadas.

## 1. Resumo executivo

O **Faction Dynamics Engine** é uma biblioteca de simulação socioeconômica e político-institucional escrita em **Rust**, independente de jogos. Seu propósito é criar um mundo persistente onde indivíduos, organizações, instituições e territórios interagem mesmo sem a presença de um jogador. Recursos determinam o que uma facção consegue realizar; pessoas têm necessidades e interesses próprios; mortes, prisões, denúncias, crises financeiras e escolhas de governança afetam o funcionamento das organizações. O simulador será observável por um **dashboard web** com mapas em duas escalas, linha do tempo de eventos e inspeção causal.

O primeiro produto será um **laboratório de simulação** autônomo, e não um jogo completo. Uma segunda fase poderá disponibilizar **adaptadores para mods** de RPGs e jogos de estratégia. O núcleo não pode depender de Phaser, do servidor HTTP, de scripts de jogos, da interface gráfica nem de marcas ou universos proprietários.

## 2. Problema que queremos resolver

Jogos costumam ter facções com reputação, controle territorial e antagonismo predeterminados. Muitos registram resultados de missões, mas não modelam consistentemente as relações entre abastecimento, capacidade de atuação, governança, população e legitimidade. O FDE quer permitir, por exemplo:

1. Um comerciante independente fornece combustível a uma guarda local.
2. A guarda retoma patrulhas antes suspensas pela escassez.
3. O risco em uma estrada diminui; mais moradores e fornecedores passam a utilizá-la.
4. A arrecadação e a disponibilidade de alimentos crescem.
5. Uma organização clandestina perde receita e precisa decidir entre reorganizar-se, negociar ou mudar de mercado.
6. Um oficial implicado em desvio de verba pode ser investigado, preso ou absolvido, com consequências diferentes sobre o cargo e a instituição.

Esses encadeamentos devem surgir **das regras e dos estados**, não de um roteiro especial para cada situação.

## 3. Princípios de projeto

| Código | Princípio | Consequência de projeto |
|---|---|---|
| P01 | Autonomia do mundo | A simulação avança sem avatar, jogador ou câmera carregada. |
| P02 | Autonomia individual | Afiliação é opcional; necessidades pessoais permanecem relevantes mesmo para filiados. |
| P03 | Instituições ≠ pessoas | Cargos persistem quando ocupantes morrem, somem ou são presos. |
| P04 | Recursos ≠ influência ≠ poder | Recursos só produzem efeito quando convertidos em capacidade e relações. |
| P05 | Estado ≠ percepção | Um NPC pode decidir com informação incompleta ou equivocada. |
| P06 | Território ≠ propriedade ≠ jurisdição | Presença e controle de uma região podem ser compartilhados ou contestados. |
| P07 | Emergência explicável | Toda decisão relevante emite causa, regra, entradas e alterações de estado. |
| P08 | Determinismo operacional | Mesma versão, seed, cenário e comandos ordenados → mesmo resultado. |
| P09 | Portabilidade | Adaptadores traduzem capacidades; nenhum jogo define o domínio central. |
| P10 | Degradação coerente | Se um jogo não representa cisões nativas, a transformação é restringida/adaptada. |
| P11 | Simplicidade visual deliberada | Mapas quadriculados e figuras geométricas; debug vale mais que realismo gráfico. |
| P12 | Propriedade intelectual responsável | Inspiração conceitual, sem copiar códigos, assets ou implementar sem revisão reivindicações patenteadas. |

## 4. Objetivos e não objetivos

**Objetivos do MVP:** simular 3 facções com 12–50 NPCs persistentes, incluindo independentes; recursos básicos e gargalos; um mundo em tiles e um quadrante navegável; movimento e rotinas simplificadas; morte/prisão/desmoralização de líderes; sucessão institucional simples; execução por ticks determinísticos; painel web com inspeção de entidades, mapa e causalidade; comandos de intervenção e testes repetíveis.

**Não objetivos do MVP:** multiplayer, gráficos 3D, combate tático complexo, clima sofisticado, agricultura por planta, genealogia, linguagem natural generativa, geração autônoma de quests, integração direta com um RPG comercial, publicação de um universo proprietário, economia totalmente realista, simular cada morador de cidades grandes como um agente individual.

## 5. Perfis de uso

**Desenvolvedor de regras:** pausa o mundo, injeta recursos, mata um líder de teste, inspeciona eventos e verifica invariantes. **Designer de cenários:** edita regiões, objetos e regras por JSON/Tiled. **Pesquisador de comportamento emergente:** reproduz a mesma seed com políticas diferentes, exporta métricas. **Criador de mod:** traduz eventos do jogo para comandos do core e materializa efeitos permitidos pelo adaptador. **Jogador observador:** acompanha o mapa, seleciona indivíduos e entende as transformações históricas.

## 6. História principal de produto

> Em um mundo que funciona sem mim, quero alterar recursos, relações ou pessoas e acompanhar consequências realistas e explicáveis em indivíduos, facções e territórios — inclusive aquelas que eu não pretendia causar.

### Histórias derivadas

- Como NPC independente, posso residir ou negociar em áreas controladas por várias organizações sem precisar me filiar a nenhuma.
- Como organização, posso ter recursos sem dispor dos profissionais, rotas ou legitimidade para empregá-los.
- Como instituição judicial, posso avaliar processos conforme competências e disponibilidade, sem converter toda acusação em condenação automática.
- Como usuário do dashboard, posso saber **por que** a disponibilidade de patrulhas caiu e de onde veio a escassez.
- Como autor de adaptador, posso limitar o conjunto de fenômenos a situações representáveis pelo jogo-alvo.

## 7. Unidades conceituais do domínio

- **Pessoa / NPC:** identidade, necessidades, habilidades, crenças, compromissos, localização, atividades.
- **Organização / facção:** conjunto de pessoas, papéis, normas, ativos, recursos e relacionamentos; pode ser polícia, tribunal, milícia, empresa, sindicato, guilda etc.
- **Grupo interno:** coalizão, ala ou departamento de uma organização, não necessariamente uma facção nativa distinta.
- **Cargo:** posição institucional independente do ocupante e com regra de sucessão.
- **Território:** local com geografia, recursos, população, infraestruturas e relações de presença/controle/jurisdição.
- **Ação:** decisão executável sujeita a custo, condições e duração.
- **Evento:** registro do fato ocorrido, suas alterações e razões rastreáveis.
- **Projeção:** tradução do estado FDE para as capacidades de uma engine externa.

## 8. Métricas de sucesso

1. **Correção:** invariantes de saldos, filiação, cargos e causalidade sem violações em testes automatizados.
2. **Reprodutibilidade:** hash do estado e da sequência de eventos idêntico em execuções equivalentes.
3. **Observabilidade:** rastrear até a causa de pelo menos cinco tipos de efeitos indiretos (escassez → patrulha, etc.).
4. **Autonomia:** cenário produz transferências, decisões e efeitos sem comandos de usuário.
5. **Neutralidade visual:** abrir/fechar o quadrante não altera estado econômico/institucional.
6. **Portabilidade:** nenhum módulo de `fde-core` importa web, renderização ou engine de terceiros.
7. **Facilidade de adoção:** rodar cenário e dashboard localmente com comandos documentados.

## 9. Decisões registradas e hipóteses

**Decidido:** Rust para o core; simulação autônoma primeiro; visualização web; mundo e quadrante; NPCs independentes; instituições policiais/judiciais também são organizações; criar novas facções é opcional por jogo; modo observação + intervenção de debug; arquitetura orientada a eventos e explicabilidade.

**Propostas a validar:** 1 tick = 1 hora; mundo 24×24 e quadrante 32×32; Axum/SSE, Vue/TypeScript, Phaser e Tiled; licença Apache 2.0 para código, CC BY-SA 4.0 para documentação; bibliotecas ECS apenas se justificadas por medição.

## 10. Relação com outros documentos

Continue em [FDE-02 (Mundo)](02_mundo_territorios_mapas.md), [FDE-03 (Agentes)](03_npcs_necessidades_autonomia.md), [FDE-07 (Tempo e eventos)](07_motor_tempo_eventos_determinismo.md) e [FDE-10 (Roadmap)](10_roadmap_testes_modding_licencas.md).


## 11. Quatro escopos explícitos (decisão v0.2)

O projeto possui quatro produtos conceituais diferentes: (1) **FDE Core**, obrigatório, agnóstico de cenário; (2) **Environment Provider**, serviço opcional que traduz localização, acessibilidade e oportunidades em capacidades; (3) **Game Adapter/Projection**, integração específica de jogo que lê observações e confirma efeitos; e (4) **Simulation Lab**, demonstrador web com mapas, cenários sintéticos e debug. O requisito de visualizar um mundo 24×24 e quadrantes 32×32 é **exclusivo do laboratório**. Não será obrigatório em Fallout, RimWorld, Bannerlord ou Kingdom Come.

O FDE pode executar um cenário de governança com pessoas, cargos, estoques e contratos **sem uma única célula espacial**. Rios, relevo e produção por tile só aparecem quando o ambiente oferece essas capacidades. Veja [FDE-11](11_fronteiras_fde_laboratorio_adaptadores.md) e [FDE-12](12_contratos_de_ambiente_e_recursos.md).

### Separação operacional

| Preocupação | Quem a implementa |
|---|---|
| Salários, legitimidade, morte de líder, sucessão | FDE Core |
| Água de purificador, acesso a fonte e rota conhecida | Provedor de ambiente ou adaptador, se disponível |
| Criar terreno e personagens geométricos para testes | Simulation Lab |
| Ler NPCs e efetivar mudanças físicas dentro de Fallout/RimWorld | Game Adapter + Projection |

**Critério:** a cadeia causal institucional deve permanecer funcional se removermos os módulos de mapas e o frontend.
