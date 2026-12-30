package ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import ui.atoms.AppCard
import ui.atoms.AppSurface

@Composable
fun NoPureSurfacePassing() {
    Box(Modifier.background(AppColors.BackgroundDark))
    Box(Modifier.background(Color(0xFF0A0A0A)))
}

@Composable
fun NoPureSurfaceFailing() {
    Box(Modifier.background(Color.Black))
    Box(Modifier.background(Color(0xFFFFFFFF)))
    Box(Modifier.background(Color(255, 255, 255)))
    Box(Modifier.background(Color(0f, 0f, 0f)))
    AppSurface {}
    androidx.compose.material3.Surface(color = Color.White) {}
    Scaffold(containerColor = Color(0xFF000000)) {}
    CardDefaults.cardColors(containerColor = Color.White)
}
