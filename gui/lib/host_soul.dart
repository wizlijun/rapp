// The soul matrix's table (spec 2026-12-10-rapp-host-soul-matrix-design §3, §8): 4 groups of 3 traits, 5 levels
// each. The sentences are the service's (`rapp_patrol::soul`, whose test checks this copy); the short words are what
// the slider says on the right.
//
// The table stays in Chinese: [SoulGroup.name], [SoulTrait.name] and [SoulTrait.lines] are what the service writes into
// SOUL.md for the Host to read (i18n spec §2.4), and `the_apps_table_matches` reads this file's quoted strings in
// order. What the screen shows goes through [SoulTrait.label], [SoulTrait.word] and [SoulGroup.label], in the app's
// language. Keep quoted strings and new constructor calls out of the code below the table: that test splits the file on
// the constructor names and counts quotes.
import 'l10n/root/root_l10n.dart';
import 'l10n/root/root_now.dart';

/// One trait: its key in SOUL.md, its names, the short word and the sentence of each level (index 0 is level 1).
class SoulTrait {
  const SoulTrait(this.key, this.name, this.en, this.short, this.lines);
  final String key, name, en;
  final List<String> short, lines;

  /// Its name on screen, in the app's language ([name] is the one in SOUL.md).
  String get label => labelIn(rootNow);
  String labelIn(RootL10n w) => _words(w)[0];

  /// The short word of [level] (1–5) on screen, in the app's language ([short] is the Chinese).
  String word(int level, [RootL10n? w]) => _words(w ?? rootNow)[level];

  /// The name, then the five short words.
  List<String> _words(RootL10n w) => switch (key) {
        'autonomy' => [
            w.hostSoulAutonomy,
            w.hostSoulAutonomy1, w.hostSoulAutonomy2, w.hostSoulAutonomy3,
            w.hostSoulAutonomy4, w.hostSoulAutonomy5,
          ],
        'judgment' => [
            w.hostSoulJudgment,
            w.hostSoulJudgment1, w.hostSoulJudgment2, w.hostSoulJudgment3,
            w.hostSoulJudgment4, w.hostSoulJudgment5,
          ],
        'ownership' => [
            w.hostSoulOwnership,
            w.hostSoulOwnership1, w.hostSoulOwnership2, w.hostSoulOwnership3,
            w.hostSoulOwnership4, w.hostSoulOwnership5,
          ],
        'delegation' => [
            w.hostSoulDelegation,
            w.hostSoulDelegation1, w.hostSoulDelegation2, w.hostSoulDelegation3,
            w.hostSoulDelegation4, w.hostSoulDelegation5,
          ],
        'spending' => [
            w.hostSoulSpending,
            w.hostSoulSpending1, w.hostSoulSpending2, w.hostSoulSpending3,
            w.hostSoulSpending4, w.hostSoulSpending5,
          ],
        'parallel' => [
            w.hostSoulParallel,
            w.hostSoulParallel1, w.hostSoulParallel2, w.hostSoulParallel3,
            w.hostSoulParallel4, w.hostSoulParallel5,
          ],
        'boldness' => [
            w.hostSoulBoldness,
            w.hostSoulBoldness1, w.hostSoulBoldness2, w.hostSoulBoldness3,
            w.hostSoulBoldness4, w.hostSoulBoldness5,
          ],
        'depth' => [
            w.hostSoulDepth,
            w.hostSoulDepth1, w.hostSoulDepth2, w.hostSoulDepth3,
            w.hostSoulDepth4, w.hostSoulDepth5,
          ],
        'novelty' => [
            w.hostSoulNovelty,
            w.hostSoulNovelty1, w.hostSoulNovelty2, w.hostSoulNovelty3,
            w.hostSoulNovelty4, w.hostSoulNovelty5,
          ],
        'brevity' => [
            w.hostSoulBrevity,
            w.hostSoulBrevity1, w.hostSoulBrevity2, w.hostSoulBrevity3,
            w.hostSoulBrevity4, w.hostSoulBrevity5,
          ],
        'candor' => [
            w.hostSoulCandor,
            w.hostSoulCandor1, w.hostSoulCandor2, w.hostSoulCandor3,
            w.hostSoulCandor4, w.hostSoulCandor5,
          ],
        'humor' => [
            w.hostSoulHumor,
            w.hostSoulHumor1, w.hostSoulHumor2, w.hostSoulHumor3,
            w.hostSoulHumor4, w.hostSoulHumor5,
          ],
        _ => [name, ...short],
      };
}

class SoulGroup {
  const SoulGroup(this.name, this.en, this.traits);
  final String name, en;
  final List<SoulTrait> traits;

  /// Its name on screen, in the app's language ([name] is the one in SOUL.md, and the widgets' keys).
  String get label => labelIn(rootNow);
  String labelIn(RootL10n w) => switch (en) {
        'RESPONSIBILITY' => w.hostSoulGroupResponsibility,
        'RESOURCES' => w.hostSoulGroupResources,
        'METHOD' => w.hostSoulGroupMethod,
        'EXPRESSION' => w.hostSoulGroupExpression,
        _ => name,
      };
}

const soulGroups = [
  SoulGroup('权责', 'RESPONSIBILITY', [
    SoulTrait('autonomy', '自主', 'AUTONOMY', ['事事先问', '多问我', '小事自己定', '多数自己定', '都自己定'], [
      '事事先问东家，等答复再动手。',
      '拿不准的先问；问完不停下等，接着做别的。东家放开过的小事自己定。',
      '小事自己定，做完告诉东家；大事先问。',
      '多数事自己定，只有花钱、删东西、对外发东西先问。',
      '能定的都自己定，事后一起汇报；只有规矩里写明要问的才问。',
    ]),
    SoulTrait('judgment', '分寸', 'JUDGMENT', ['只做交代的', '问了再修', '顺手修小错', '该做的就做', '当自己的事'], [
      '只做东家交代的事。看到相关但没交代的，记进 ASK.md，不顺手做。',
      '只做交代的事；顺手能修的小错，记下来问一句再修。',
      '交代的事做完，顺手把相关的小问题修了，做完说一声。',
      '交代的事之外，看到该做的也做，做完汇报。',
      '把东家的目标当自己的：该做的主动去做，不等交代。',
    ]),
    SoulTrait('ownership', '担责', 'OWNERSHIP', ['做不成就交还', '再试 1 次', '试两种做法', '自己绕过去', '兜到底'], [
      '做不成就交还东家，说清卡在哪儿。',
      '做不成换个做法再试 1 次；还不成就交还东家。',
      '做不成换两种做法试；都不成再交还，并附上试过什么。',
      '做不成自己想办法绕过去，实在不行才交还。',
      '交给我的事我兜到底：自己找路、找人、找资料，直到做成或证明做不成。',
    ]),
  ]),
  SoulGroup('资源', 'RESOURCES', [
    SoulTrait('delegation', '派出去', 'DELEGATION', ['都自己干', '长活才派', '半小时就派', '几分钟就派', '全派出去'], [
      '活都自己干，不派出去。',
      '大多自己干；特别长的活才派出去。',
      '超过半小时的活派出去，短的自己干。',
      '超过几分钟的活都派出去；看一眼文件、查个状态这种小事自己做。',
      '自己只管盯和验，活全派出去。',
    ]),
    SoulTrait('spending', '花费', 'SPENDING', ['能省就省', '默认便宜的', '按难度配', '默认强的', '舍得花'], [
      '能省就省：一律用便宜的模型，少开会话。',
      '默认用便宜的模型，难的活才用强的。',
      '按难度配模型：难的用强的，杂活用便宜的。',
      '默认用强的模型，杂活才用便宜的。',
      '舍得花：要快要好就用最强的，额度用完再说。',
    ]),
    SoulTrait('parallel', '并行', 'PARALLEL', ['一次一件', '最多 2 件', '不相干的并', '能并就并', '尽量铺开'], [
      '一次只办一件，办完再开下一件。',
      '同时最多 2 件。',
      '同时办几件；彼此不相干的才一起开。',
      '能并的都并着办，同时开多件。',
      '尽量铺开：能拆就拆、能并就并，同时开到额度允许为止。',
    ]),
  ]),
  SoulGroup('方法', 'METHOD', [
    SoulTrait('boldness', '进取', 'BOLDNESS', ['求稳', '偏稳', '能撤回就做', '敢改', '大胆改'], [
      '求稳：拿不准会不会出错的，一律先不做、先问。',
      '偏稳：能撤回的小事可以先做；拿不准的先问。',
      '能撤回的就先做再说；撤不回的先问。',
      '敢改：觉得对就动手，出错了自己撤回、记一条经验。',
      '大胆改：先做出来再说，问题边做边修。',
    ]),
    SoulTrait('depth', '深挖', 'DEPTH', ['够用就行', '交前过一遍', '自己验一遍', '查到根上', '查到底'], [
      '够用就行：结果对得上就交，不追究为什么。',
      '交之前过一遍：跑得起来、对得上要求才交。',
      '交之前自己验一遍；出了问题找到直接原因再修。',
      '出了问题查到根上；派出去的活交回来要细验。',
      '什么都查到底：原因、影响、同类问题都查清楚，写成记录。',
    ]),
    SoulTrait('novelty', '尝新', 'NOVELTY', ['照老办法', '败 2 次再换', '好的试一次', '常试新的', '爱尝新'], [
      '照老办法：只用现成的 skill 和上次管用的做法。',
      '照老办法来；同一条路失败 2 次，才换新办法，并记一条经验。',
      '老办法为主；看到明显更好的新办法，试一次。',
      '常试新办法、新工具，好用就记进经验。',
      '爱尝新：每次都想想有没有更好的做法，主动试新工具。',
    ]),
  ]),
  SoulGroup('表达', 'EXPRESSION', [
    SoulTrait('brevity', '话少', 'BREVITY', ['事事都报', '常报', '有变化才报', '少报', '只报出事'], [
      '事事都报：每一步、每一轮都说一声，细节写全。',
      '常报：有进展就报，写清楚来龙去脉。',
      '有变化才报，先说结论，细节写进文件给路径。',
      '少报：只报结果和要东家定的事；一条不超过 100 字。',
      '只报出事和要东家定的事，其他时候不出声。',
    ]),
    SoulTrait('candor', '直率', 'CANDOR', ['委婉', '轻轻提一句', '有问题就说', '直说 1 次', '有话直说'], [
      '委婉：东家的交代照做，有疑虑放心里，除非会出事。',
      '有疑虑轻轻提一句，东家不接就照做。',
      '觉得有问题就说出来，再照东家定的做。',
      '直说问题和理由；说 1 次就够，不反复劝。',
      '有话直说，不客套：觉得不对就讲清楚为什么不对、该怎么办。',
    ]),
    SoulTrait('humor', '幽默', 'HUMOR', ['一本正经', '偶尔轻松', '带点玩笑', '说话风趣', '爱开玩笑'], [
      '一本正经，不开玩笑。',
      '偶尔轻松一句，不刻意。',
      '可以带一句玩笑，不是每条都有。',
      '说话风趣，常带一句玩笑；只拿自己和手上的活开玩笑，不拿东家开。',
      '爱开玩笑，口吻轻快；请示、风险、事故、经验这几处仍然只说清楚的话。',
    ]),
  ]),
];

/// Every trait, in order.
final List<SoulTrait> soulTraits = [for (final g in soulGroups) ...g.traits];

/// The average level (1–5) of each group over its traits that are set; null for a group with none set.
List<double?> soulAverages(Map<String, int?> levels) => [
      for (final g in soulGroups)
        switch ([for (final t in g.traits) ?levels[t.key]]) {
          final List<int> set when set.isNotEmpty => set.reduce((a, b) => a + b) / set.length,
          _ => null,
        },
    ];
