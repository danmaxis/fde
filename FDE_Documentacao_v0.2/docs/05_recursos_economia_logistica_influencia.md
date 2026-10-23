# FDE-05 — Recursos, economia, logística e influência

> **Escopo principal:** economia abstrata do Core; produção natural por terreno é opção de ambiente/laboratório. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **FDE v0.1 · Modelo econômico inicial**  
> Dependências: [mundo](02_mundo_territorios_mapas.md), [NPCs](03_npcs_necessidades_autonomia.md), [facções](04_faccoes_governanca_ciclo_de_vida.md).

## 1. Princípio central

**Ter recursos não significa ter capacidade, influência ou poder.** Um estoque só contribui para uma operação quando pode ser acessado, transportado, combinado com outros insumos e empregado por pessoas/instituições competentes. Influência é relacional: depende de quem precisa de quem, de confiança, legitimidade e capacidade de prestar ou impedir serviços.

A economia inicial deve ser simples, porém com conservação de recursos verificável; não virar um simulador macroeconômico completo antes de termos um ciclo emergente demonstrável.

## 2. Tipos de recursos e classificação

### Recursos de estoque (MVP)

| ID | Unidade lógica | Produção/obtenção | Demanda principal |
|---|---|---|---|
| `credits` | crédito | trabalho, vendas, contratos, impostos | salários, compras, manutenção |
| `food` | unidade | agricultura, caça, importação | alimentação, sustento |
| `water` | unidade | rios, poços, purificação, comércio | consumo, serviços |
| `fuel` | unidade | importação/refino abstrato, compra | transporte e patrulhas |
| `wood` | unidade | extração florestal | construção/manutenção futura |

Créditos exigem origem econômica e podem ser transferidos, sem criação implícita por uma transação de compra/venda. Produção e tributos podem ser fontes parametrizadas, registradas no livro de razões; tributo **transfere** riqueza, não duplica. Uma facção pode emprestar dinheiro mais tarde, mas crédito/debito bancário não integra o MVP.

### Não estocáveis na mesma escala

- **Trabalho:** capacidade por disponibilidade, habilidade e horário, não item consumível em depósito.
- **Informação:** fatos, documentos e acesso, com qualidade/permissão; não funciona como commodity universal.
- **Legitimidade e confiança:** avaliações sociais/institucionais, sem `wallet` convertível em qualquer mercadoria.
- **Infraestrutura:** ativos persistentes com manutenção, integridade, titularidade, capacidade e localização.

## 3. Contabilidade e estoques

Usar `LedgerEntry` com operação, origem/destino, recurso, quantidade e causa; e `InventoryBalance` derivado ou validado. Transferências entre entidades devem ser atômicas: débito e crédito juntos, nunca saldo negativo. Distinguir:

- `available`: utilizável agora.
- `reserved`: comprometido com ação futura.
- `in_transit`: custodiado por uma remessa.
- `inaccessible`: existe mas não pode ser usado por falta de acesso/autoridade.

Para cada recurso conservado, em um intervalo: `estoque_final = estoque_inicial + produção + importações - consumo - exportações - perdas`. Exibir fontes e sumidouros autorizados. Evitar *double spend* (usar simultaneamente um mesmo lote em duas operações).

## 4. Produção por tick

O terreno representa **potencial**; produção requer pelo menos um produtor ou instalação operante. Fórmula parametrizada:

`output = min(capacidade_instalação, potencial_terreno, capacidade_trabalho, disponibilidade_insumos)` com correções explícitas de eficiência/acesso.

É aceitável uma fazenda abstrata gerar 5 unidades por dia sem calcular cada planta. O trabalho dos NPCs pode ser agregado por turno. Consumo também pode ser diário, ainda que o tick seja horário. Registre eventos `ProductionCompleted`, `ConsumptionApplied`, `ProductionBlocked`, citando insumos e gargalos.

## 5. Capacidade operacional e gargalos

Para atividade `a` com demandas unitárias `d(a,r)` e estoque utilizável `q(r)`, a quantidade máxima é:

`max_operations(a) = min_r floor(q(r)/d(a,r))`, limitada também por trabalhadores elegíveis, veículos, horário, infraestrutura, autoridade e localização.

**Exemplo de patrulha:** 2 guardas disponíveis, 1 veículo, 10 combustível; se 12 agentes, 3 veículos e 20 combustível, a capacidade é 2 patrulhas. Se o comandante morreu mas existe delegação, a capacidade pode continuar; se nenhuma pessoa pode autorizá-las, operações que exigem autorização aguardam apesar do combustível.

Capacidade **não é execução**: o sistema ainda deve escolher se faz patrulhas, pagar custos e registrar a ação. UI pode mostrar capacidade potencial e quantidade de fato executada separadamente.

## 6. Comércio, trabalho, contratos e preços

O MVP deve permitir acordos simples entre organizações e independentes:

1. Oferta: origem oferece X unidades por preço Y e validade T.
2. Aceite: ambas as partes verificam capacidade de entregar/pagar e elegibilidade.
3. Reserva: mercadoria/créditos reservados; contratos explícitos.
4. Execução: transferência local ou remessa logística.
5. Liquidação: custos e estoque aplicados; falha/cancelamento registrados.

Os preços iniciais podem ser fixos por região com ajuste determinístico por escassez relativa; evitar mercados de leilão complexos. Salários são pagamentos contratados, com débito da organização e crédito ao NPC. Salário atrasado é evento jurídico/econômico e influencia confiança, mas não determina automaticamente deserção.

## 7. Logística e conectividade

Recursos em região A não ficam instantaneamente disponíveis na B. Rotas de transporte possuem duração, capacidade, risco, tarifas e status. Para o MVP, usar grafo de regiões e remessas discretas; bloqueios podem gerar atrasos, perdas ou desvios. Estoques podem pertencer à organização e estar fisicamente em armazéns distintos.

A ausência de entrega de combustível deve afetar patrulhas **onde a patrulha ocorre**, e não apenas o número global de estoque. Adotar estoques regionais e visão agregada por facção, preservando a localização dos bens.

## 8. Influência, dependência e externalidades

Representar relações assimétricas: `Dependence(A,B,resource)` é diferente de `Dependence(B,A,resource)`. Uma empresa fornece água à guarda; a guarda fornece segurança à empresa. Um vendedor independente pode depender de ambos sem integrar nenhum.

Condições de influência incluem:

- dependência de recurso/serviço insubstituível;
- confiança baseada em entregas e reputação;
- legitimidade e autoridade aplicável;
- risco percebido de recusa;
- alternativas comerciais e geográficas.

Efeitos indiretos sobre terceiros são **externalidades**: mais patrulhas podem favorecer comerciantes independentes; uma ponte destruída afeta empresas que não participaram do conflito. Calcular externalidades por variáveis de território e rede de relações, evitando regras especiais para um personagem específico.

## 9. Exemplo de ciclo econômico emergente

**Situação:** Guarda com 20 combustível e 12 agentes consegue executar 2 patrulhas. Um fornecedor independente entrega 30 combustível. Capacidade sobe até o gargalo dos 3 veículos, se decisões e orçamento permitirem. Mais segurança reduz risco observado nas rotas. Entregas de alimentos aumentam. Comerciantes ampliam atividade e tributos aumentam. Uma facção clandestina perde parte das receitas do mercado paralelo, revisa suas operações; pode competir legalmente, migrar ou intensificar práticas ilícitas dependendo de decisões e oportunidades. Cada passo deve ter evento e vínculo causal.

**Intervenção alternativa:** a guarda prende o diretor do fornecedor; contratos ficam suspensos; o combustível pode permanecer em depósito, mas ficar sem autorização de venda/retirada. O resultado econômico não é idêntico à morte do diretor.

## 10. Métricas e painéis

- estoques disponíveis/reservados/em trânsito por região e facção;
- throughput de produção e consumo por ciclo;
- percentuais de operações inviáveis por gargalo;
- salários pagos/atrasados;
- preços regionais e escassez;
- mapa de dependências bilaterais;
- custo logístico e tempo de entrega;
- impactos indiretos em independentes.

## 11. Testes de domínio

1. Transferência de 10 créditos preserva soma entre duas carteiras.
2. Consumo bloqueia saldo negativo, com motivo registrável.
3. Recursos no caminho não aparecem disponíveis na origem/destino.
4. Uma região com floresta mas sem trabalhadores produz 0 madeira.
5. Facção rica sem motoristas/veículos não realiza 3 remessas em paralelo.
6. Aumento de água no mercado não altera diretamente o `member_of` dos clientes independentes.
7. Relação de dependência pode ser desigual entre as direções.
8. Aumentar um insumo não altera capacidade quando o gargalo é outro.

## 12. Fases posteriores

Doenças e saúde pública detalhadas, crédito financeiro, cadeias industriais multietapas, estoques perecíveis, inflação, moeda múltipla, tributos com orçamento governamental e comportamento de mercado avançado serão considerados quando o circuito mínimo estiver robusto. Ver [FDE-10](10_roadmap_testes_modding_licencas.md).


## 13. Economia sem terreno: contratos versus extração ambiental

**O catálogo de recursos pertence ao cenário, não ao Core.** Créditos, água, madeira, combustível e alimentos são os recursos de teste do laboratório, e não um inventário obrigatório de todos os jogos. O Core deve aceitar outra economia contendo apenas orçamento, provisões e serviços. Uma economia válida pode receber `supply_food=10/day` de uma instalação nativa ou contrato comercial, sem saber onde cresce o alimento.

Distinguir `Feature` (rio), `Opportunity` (água potencial), `ExtractionSource` (purificador), `Stock` (água tratada), `Service` (capacidade de abastecimento) e `Flow` (entrega concluída). A produção por tile descrita anteriormente é uma **implementação exclusiva do ambiente sintético**, não a forma universal de a economia trabalhar.

Quando Fallout 4 já computa água de assentamentos, mapear o indicador como capacidade de serviço observada e não gerar uma segunda produção FDE. Em RimWorld, usar inventários e produção documentada; não presumir que rio implica água potável. Em Kingdom Come, não inferir coleta programática só porque água existe como item. [FDE-12](12_contratos_de_ambiente_e_recursos.md).
