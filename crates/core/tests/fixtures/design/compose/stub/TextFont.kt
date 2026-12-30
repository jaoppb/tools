package androidx.compose.ui.text.font

class FontFamily {
    companion object {
        val Default = FontFamily()
        val SansSerif = FontFamily()
        val Serif = FontFamily()
        val Monospace = FontFamily()
    }
}

class FontWeight(val weight: Int) {
    companion object {
        val Normal = FontWeight(400)
        val Medium = FontWeight(500)
        val SemiBold = FontWeight(600)
        val Bold = FontWeight(700)
        val W400 = Normal
        val W700 = Bold
    }
}
