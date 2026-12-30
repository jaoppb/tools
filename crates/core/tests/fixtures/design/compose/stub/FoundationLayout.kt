package androidx.compose.foundation.layout

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp

fun Modifier.size(size: Dp): Modifier = this
fun Modifier.size(width: Dp, height: Dp): Modifier = this
fun Modifier.width(width: Dp): Modifier = this
fun Modifier.height(height: Dp): Modifier = this
fun Modifier.requiredSize(size: Dp): Modifier = this
fun Modifier.requiredSize(width: Dp, height: Dp): Modifier = this
fun Modifier.requiredWidth(width: Dp): Modifier = this
fun Modifier.requiredHeight(height: Dp): Modifier = this
fun Modifier.sizeIn(
    minWidth: Dp = Dp(0f),
    minHeight: Dp = Dp(0f),
    maxWidth: Dp = Dp(Float.POSITIVE_INFINITY),
    maxHeight: Dp = Dp(Float.POSITIVE_INFINITY),
): Modifier = this

@Composable
fun Box(modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}

@Composable
fun Row(modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}

@Composable
fun Column(modifier: Modifier = Modifier, content: @Composable () -> Unit = {}) {}
