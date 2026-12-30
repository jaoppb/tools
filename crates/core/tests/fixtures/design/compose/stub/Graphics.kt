package androidx.compose.ui.graphics

@JvmInline
value class Color(val value: ULong) {
    companion object {
        val Black = Color(0xFF000000UL)
        val White = Color(0xFFFFFFFFUL)
        val Red = Color(0xFFFF0000UL)
        val Green = Color(0xFF00FF00UL)
        val Blue = Color(0xFF0000FFUL)
        val Gray = Color(0xFF888888UL)
        val Transparent = Color(0x00000000UL)
        val Unspecified = Color(0x00000000UL)
    }
}

fun Color(color: Long): Color = Color(color.toULong())
fun Color(color: Int): Color = Color(color.toULong())
fun Color(red: Float, green: Float, blue: Float, alpha: Float = 1f): Color = Color(0UL)
fun Color(red: Int, green: Int, blue: Int, alpha: Int = 255): Color = Color(0UL)
