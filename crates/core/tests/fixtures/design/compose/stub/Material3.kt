package androidx.compose.material3

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit

@Composable
fun Text(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = Color.Unspecified,
    fontSize: TextUnit = TextUnit(0f),
    fontWeight: FontWeight? = null,
    fontFamily: FontFamily? = null,
    style: TextStyle = TextStyle(),
) {}

@Composable
fun Icon(
    imageVector: Any? = null,
    contentDescription: String?,
    modifier: Modifier = Modifier,
    tint: Color = Color.Unspecified,
) {}

@Composable
fun Scaffold(
    modifier: Modifier = Modifier,
    containerColor: Color = Color.Unspecified,
    content: @Composable () -> Unit = {},
) {}

class CardColors

object CardDefaults {
    fun cardColors(containerColor: Color = Color.Unspecified): CardColors = CardColors()
    fun elevatedCardColors(containerColor: Color = Color.Unspecified): CardColors = CardColors()
    fun outlinedCardColors(containerColor: Color = Color.Unspecified): CardColors = CardColors()
}

@Composable
fun Button(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun OutlinedButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun TextButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun ElevatedButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun FilledTonalButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}

@Composable
fun IconButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun FilledIconButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun FilledTonalIconButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun OutlinedIconButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}

@Composable
fun IconToggleButton(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun FilledIconToggleButton(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun FilledTonalIconToggleButton(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun OutlinedIconToggleButton(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}

@Composable
fun FloatingActionButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun SmallFloatingActionButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun LargeFloatingActionButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
@Composable
fun ExtendedFloatingActionButton(onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}

@Composable
fun TextField(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier) {}
@Composable
fun OutlinedTextField(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier) {}

@Composable
fun Checkbox(checked: Boolean, onCheckedChange: ((Boolean) -> Unit)?, modifier: Modifier = Modifier) {}
@Composable
fun TriStateCheckbox(state: Any?, onClick: (() -> Unit)?, modifier: Modifier = Modifier) {}
@Composable
fun Switch(checked: Boolean, onCheckedChange: ((Boolean) -> Unit)?, modifier: Modifier = Modifier) {}
@Composable
fun RadioButton(selected: Boolean, onClick: (() -> Unit)?, modifier: Modifier = Modifier) {}

@Composable
fun Slider(value: Float, onValueChange: (Float) -> Unit, modifier: Modifier = Modifier) {}
@Composable
fun RangeSlider(value: ClosedFloatingPointRange<Float>, onValueChange: (ClosedFloatingPointRange<Float>) -> Unit, modifier: Modifier = Modifier) {}

@Composable
fun AssistChip(onClick: () -> Unit, label: @Composable () -> Unit = {}, modifier: Modifier = Modifier) {}
@Composable
fun ElevatedAssistChip(onClick: () -> Unit, label: @Composable () -> Unit = {}, modifier: Modifier = Modifier) {}
@Composable
fun FilterChip(selected: Boolean, onClick: () -> Unit, label: @Composable () -> Unit = {}, modifier: Modifier = Modifier) {}
@Composable
fun ElevatedFilterChip(selected: Boolean, onClick: () -> Unit, label: @Composable () -> Unit = {}, modifier: Modifier = Modifier) {}
@Composable
fun InputChip(selected: Boolean, onClick: () -> Unit, label: @Composable () -> Unit = {}, modifier: Modifier = Modifier) {}
@Composable
fun SuggestionChip(onClick: () -> Unit, label: @Composable () -> Unit = {}, modifier: Modifier = Modifier) {}
@Composable
fun ElevatedSuggestionChip(onClick: () -> Unit, label: @Composable () -> Unit = {}, modifier: Modifier = Modifier) {}

@Composable
fun Card(modifier: Modifier = Modifier, colors: CardColors = CardDefaults.cardColors(), content: @Composable () -> Unit = {}) {}
@Composable
fun Card(onClick: () -> Unit, modifier: Modifier = Modifier, colors: CardColors = CardDefaults.cardColors(), content: @Composable () -> Unit = {}) {}
@Composable
fun ElevatedCard(modifier: Modifier = Modifier, colors: CardColors = CardDefaults.elevatedCardColors(), content: @Composable () -> Unit = {}) {}
@Composable
fun ElevatedCard(onClick: () -> Unit, modifier: Modifier = Modifier, colors: CardColors = CardDefaults.elevatedCardColors(), content: @Composable () -> Unit = {}) {}
@Composable
fun OutlinedCard(modifier: Modifier = Modifier, colors: CardColors = CardDefaults.outlinedCardColors(), content: @Composable () -> Unit = {}) {}
@Composable
fun OutlinedCard(onClick: () -> Unit, modifier: Modifier = Modifier, colors: CardColors = CardDefaults.outlinedCardColors(), content: @Composable () -> Unit = {}) {}

@Composable
fun Surface(modifier: Modifier = Modifier, color: Color = Color.Unspecified, content: @Composable () -> Unit = {}) {}
@Composable
fun Surface(onClick: () -> Unit, modifier: Modifier = Modifier, color: Color = Color.Unspecified, content: @Composable () -> Unit = {}) {}
