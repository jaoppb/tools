package io.github.jaoppb.design.compose

import dev.detekt.api.Config
import dev.detekt.api.Rule
import dev.detekt.api.RuleName
import dev.detekt.api.RuleSet
import dev.detekt.api.RuleSetId
import dev.detekt.api.RuleSetProvider
import io.github.jaoppb.design.compose.rules.AtomsLocation
import io.github.jaoppb.design.compose.rules.MinBodyFontSize
import io.github.jaoppb.design.compose.rules.MissingSemantics
import io.github.jaoppb.design.compose.rules.NoInlineTextStyle
import io.github.jaoppb.design.compose.rules.NoPureSurface
import io.github.jaoppb.design.compose.rules.NoRawColor
import io.github.jaoppb.design.compose.rules.TapTargetMin

class DesignRuleSetProvider : RuleSetProvider {
    override val ruleSetId: RuleSetId = RuleSetId("design")

    override fun instance(): RuleSet = RuleSet(
        ruleSetId,
        mapOf<RuleName, (Config) -> Rule>(
            RuleName("no-raw-color") to ::NoRawColor,
            RuleName("no-inline-text-style") to ::NoInlineTextStyle,
            RuleName("tap-target-min") to ::TapTargetMin,
            RuleName("atoms-location") to ::AtomsLocation,
            RuleName("missing-semantics") to ::MissingSemantics,
            RuleName("no-pure-surface") to ::NoPureSurface,
            RuleName("min-body-font-size") to ::MinBodyFontSize,
        ),
    )
}
