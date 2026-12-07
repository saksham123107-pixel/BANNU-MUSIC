/* BANU MUSIC — Android UI (Jetpack Compose, Material 3).
 *
 * Layout mirrors the PC app: bottom tab bar (Home / Search / Library) plus a
 * persistent now-playing bar that expands into a full player sheet.
 */
package music.banu

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.outlined.LibraryMusic
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import coil.compose.AsyncImage

private val Bg = Color(0xFF0A0A0C)
private val Surface1 = Color(0xFF111114)
private val Card = Color(0xFF1C1C22)
private val Muted = Color(0xFFA0A0AC)
private val Accent = Color(0xFF8B5CF6)
private val Accent2 = Color(0xFFFF5C8A)
private val Gradient = Brush.linearGradient(listOf(Accent, Accent2))

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            BanuTheme { BanuRoot() }
        }
    }
}

@Composable
private fun BanuTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = Accent,
            secondary = Accent2,
            background = Bg,
            surface = Surface1,
            onBackground = Color.White,
            onSurface = Color.White,
        ),
        content = content,
    )
}

private enum class Tab(val label: String) { Home("Home"), Search("Search"), Library("Library") }

@Composable
private fun BanuRoot(vm: BanuViewModel = viewModel()) {
    val state by vm.state.collectAsStateWithLifecycle()
    var tab by remember { mutableStateOf(Tab.Home) }
    var showPlayer by remember { mutableStateOf(false) }
    var showAuth by remember { mutableStateOf(false) }

    Scaffold(
        containerColor = Bg,
        bottomBar = {
            Column {
                NowPlayingBar(
                    state = state,
                    onOpen = { if (state.now != null) showPlayer = true },
                    onPlayPause = vm::togglePlay,
                    onNext = vm::next,
                )
                NavigationBar(containerColor = Surface1, tonalElevation = 0.dp) {
                    Tab.entries.forEach { t ->
                        NavigationBarItem(
                            selected = tab == t,
                            onClick = { tab = t },
                            icon = {
                                when (t) {
                                    Tab.Home -> Icon(Icons.Filled.Home, contentDescription = t.label)
                                    Tab.Search -> Icon(Icons.Filled.Search, contentDescription = t.label)
                                    Tab.Library -> Icon(Icons.Outlined.LibraryMusic, contentDescription = t.label)
                                }
                            },
                            label = { Text(t.label, fontSize = 10.sp) },
                        )
                    }
                }
            }
        },
    ) { padding ->
        Box(Modifier.fillMaxSize().padding(padding)) {
            when (tab) {
                Tab.Home -> HomeScreen(state, vm) { showAuth = !it }
                Tab.Search -> SearchScreen(state, vm)
                Tab.Library -> LibraryScreen(state, vm) { showAuth = true }
            }
            if (state.loading && state.home.rows.isEmpty()) {
                CircularProgressIndicator(Modifier.align(Alignment.Center), color = Accent)
            }
            state.error?.let { msg ->
                ErrorBanner(msg, onRetry = vm::refresh, modifier = Modifier.align(Alignment.TopCenter))
            }
            if (showPlayer) {
                PlayerSheet(state, vm) { showPlayer = false }
            }
            if (showAuth) {
                AuthSheet(
                    onClose = { showAuth = false },
                    onSubmit = { email, pass, name, done -> vm.login(email, pass, name, done) },
                )
            }
        }
    }

    // Keep the now-playing card honest if the service advances on its own.
    LaunchedEffect(state.queue, state.index) {
        if (!playerQueueSet && state.queue.isNotEmpty()) playerQueueSet = true
    }
}

/* ───────── home ───────── */

@Composable
private fun HomeScreen(state: UiState, vm: BanuViewModel, onSignedOut: (Boolean) -> Unit) {
    val signedIn = state.me != null
    LazyColumn(
        Modifier.fillMaxSize().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
        contentPadding = PaddingValues(top = 16.dp, bottom = 24.dp),
    ) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "BANU",
                    fontSize = 24.sp,
                    fontWeight = FontWeight.Black,
                    color = Color.White,
                )
                Text(
                    "  MUSIC",
                    fontSize = 12.sp,
                    letterSpacing = 4.sp,
                    color = Muted,
                )
                Spacer(Modifier.weight(1f))
                AssistChip(
                    onClick = { onSignedOut(signedIn) },
                    label = { Text((state.me?.name ?: "Sign in").take(10), fontSize = 11.sp) },
                )
            }
            Spacer(Modifier.height(6.dp))
            Text(
                "${state.home.greeting}${if (signedIn) ", " + state.me!!.name.split(" ").first() else ""}.",
                fontSize = 20.sp,
                fontWeight = FontWeight.SemiBold,
                color = Color.White,
            )
            Text(
                if (state.latencyMs > 0) "Engine reply ${state.latencyMs} ms" else "Connecting…",
                fontSize = 11.sp,
                color = Muted,
            )
        }

        items(state.home.rows) { row ->
            Column {
                Text(row.title, color = Color.White, fontWeight = FontWeight.Bold, fontSize = 16.sp)
                Spacer(Modifier.height(8.dp))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(row.tracks, key = { it.id }) { t ->
                        TrackCard(t) { vm.play(row.tracks, row.tracks.indexOf(t)) }
                    }
                }
            }
        }

        item {
            Text("Popular albums", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 16.sp)
            Spacer(Modifier.height(8.dp))
            LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(state.home.albums, key = { it.id }) { a ->
                    Column(Modifier.width(130.dp)) {
                        AsyncImage(
                            model = BanuApi.absolute(a.cover),
                            contentDescription = a.title,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.size(130.dp).clip(RoundedCornerShape(12.dp)).background(Card),
                        )
                        Text(a.title, color = Color.White, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(a.artist, color = Muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

/* ───────── search ───────── */

@Composable
private fun SearchScreen(state: UiState, vm: BanuViewModel) {
    Column(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
        Spacer(Modifier.height(16.dp))
        OutlinedTextField(
            value = state.query,
            onValueChange = vm::onQueryChange,
            placeholder = { Text("Songs, artists, albums, genres…", color = Muted, fontSize = 14.sp) },
            leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null, tint = Muted) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { }),
            shape = RoundedCornerShape(24.dp),
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(14.dp))

        val results = state.results
        if (state.query.isBlank()) {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                item { Text("Browse all", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 16.sp) }
                items(state.browse.genres.chunked(2)) { pair ->
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        pair.forEach { g ->
                            Box(
                                Modifier
                                    .weight(1f)
                                    .height(76.dp)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(
                                        Brush.linearGradient(
                                            listOf(
                                                Color(android.graphics.Color.HSVToColor(floatArrayOf((g.name.hashCode() and 0xFF) * 360f / 255f, 0.72f, 0.55f))),
                                                Card,
                                            ),
                                        ),
                                    )
                                    .clickable { vm.onQueryChange(g.name) }
                                    .padding(12.dp),
                            ) {
                                Text(g.name, color = Color.White, fontWeight = FontWeight.Bold, fontSize = 14.sp)
                            }
                        }
                        if (pair.size == 1) Spacer(Modifier.weight(1f))
                    }
                }
            }
        } else if (results != null) {
            LazyColumn(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                results.top?.let { top ->
                    item {
                        Text("Top result", color = Muted, fontSize = 12.sp)
                        TrackRow(top, state.liked.contains(top.id), vm::playSingle, { vm.like(top) })
                    }
                }
                item {
                    Text(
                        "Songs · ${results.tracks.size}",
                        color = Muted,
                        fontSize = 12.sp,
                        modifier = Modifier.padding(top = 10.dp),
                    )
                }
                itemsIndexed(results.tracks, key = { _, t -> t.id }) { i, t ->
                    TrackRow(t, state.liked.contains(t.id), { vm.play(results.tracks, i) }, { vm.like(t) })
                }
            }
        }
    }
}

/* ───────── library ───────── */

@Composable
private fun LibraryScreen(state: UiState, vm: BanuViewModel, onSignIn: () -> Unit) {
    LazyColumn(
        Modifier.fillMaxSize().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
        contentPadding = PaddingValues(top = 16.dp, bottom = 24.dp),
    ) {
        item {
            Text("Your Library", color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Bold)
        }
        if (state.me == null) {
            item {
                Column {
                    Text(
                        "Sign in to sync likes, playlists and history between your phone and PC.",
                        color = Muted,
                        fontSize = 13.sp,
                    )
                    Spacer(Modifier.height(10.dp))
                    Button(onClick = onSignIn, colors = ButtonDefaults.buttonColors(containerColor = Accent)) {
                        Text("Sign in / Sign up")
                    }
                }
            }
        } else {
            item {
                Text("Liked songs · ${state.library.size}", color = Color.White, fontWeight = FontWeight.SemiBold)
            }
            if (state.library.isEmpty()) {
                item { Text("Tap the heart on any song to save it here.", color = Muted, fontSize = 13.sp) }
            } else {
                itemsIndexed(state.library, key = { _, t -> t.id }) { i, t ->
                    TrackRow(t, true, { vm.play(state.library, i) }, { vm.like(t) })
                }
            }
            item {
                Spacer(Modifier.height(10.dp))
                Text("Playlists · ${state.playlists.size}", color = Color.White, fontWeight = FontWeight.SemiBold)
            }
            items(state.playlists, key = { it.id }) { p ->
                Row(
                    Modifier.fillMaxWidth().clickable { },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    AsyncImage(
                        model = BanuApi.absolute(p.cover),
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.size(48.dp).clip(RoundedCornerShape(8.dp)).background(Card),
                    )
                    Spacer(Modifier.width(12.dp))
                    Column {
                        Text(p.name, color = Color.White, fontSize = 14.sp, maxLines = 1)
                        Text("${p.trackCount} songs", color = Muted, fontSize = 11.sp)
                    }
                }
            }
        }
    }
}

/* ───────── components ───────── */

@Composable
private fun TrackCard(t: Track, onClick: () -> Unit) {
    Column(
        Modifier.width(132.dp).clip(RoundedCornerShape(12.dp)).clickable { onClick() },
    ) {
        AsyncImage(
            model = BanuApi.absolute(t.cover),
            contentDescription = t.title,
            contentScale = ContentScale.Crop,
            modifier = Modifier.size(132.dp).clip(RoundedCornerShape(12.dp)).background(Card),
        )
        Spacer(Modifier.height(6.dp))
        Text(t.title, color = Color.White, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(t.artist, color = Muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun TrackRow(t: Track, liked: Boolean, onClick: () -> Unit, onLike: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable { onClick() }.padding(vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AsyncImage(
            model = BanuApi.absolute(t.cover),
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = Modifier.size(44.dp).clip(RoundedCornerShape(8.dp)).background(Card),
        )
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(t.title, color = Color.White, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(t.artist, color = Muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(onClick = onLike) {
            Icon(
                imageVector = if (liked) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                contentDescription = "Like",
                tint = if (liked) Accent2 else Muted,
            )
        }
    }
}

@Composable
private fun NowPlayingBar(
    state: UiState,
    onOpen: () -> Unit,
    onPlayPause: () -> Unit,
    onNext: () -> Unit,
) {
    val now = state.now ?: return
    Surface(color = Surface1, modifier = Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp).clickable { onOpen() },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AsyncImage(
                model = BanuApi.absolute(now.cover),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.size(42.dp).clip(RoundedCornerShape(8.dp)).background(Gradient),
            )
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(now.title, color = Color.White, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(now.artist, color = Muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            IconButton(onClick = onPlayPause) {
                Icon(
                    if (state.playing) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                    contentDescription = "Play/pause",
                    tint = Color.White,
                )
            }
            IconButton(onClick = onNext) {
                Icon(Icons.Filled.SkipNext, contentDescription = "Next", tint = Color.White)
            }
        }
    }
}

@Composable
private fun PlayerSheet(state: UiState, vm: BanuViewModel, onClose: () -> Unit) {
    val now = state.now ?: return
    Surface(color = Surface1, modifier = Modifier.fillMaxSize()) {
        Column(
            Modifier.fillMaxSize().padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onClose) { Text("∨", color = Color.White, fontSize = 22.sp) }
                Spacer(Modifier.weight(1f))
                Text("NOW PLAYING", color = Muted, fontSize = 10.sp, letterSpacing = 2.sp)
                Spacer(Modifier.weight(1f))
                Spacer(Modifier.width(48.dp))
            }
            Spacer(Modifier.height(24.dp))
            AsyncImage(
                model = BanuApi.absolute(now.cover),
                contentDescription = now.title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(18.dp)).background(Card),
            )
            Spacer(Modifier.height(22.dp))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(now.title, color = Color.White, fontSize = 20.sp, fontWeight = FontWeight.Bold)
                    Text(
                        "${now.artist} · ${now.album}",
                        color = Muted,
                        fontSize = 13.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                IconButton(onClick = { vm.like(now) }) {
                    Icon(
                        if (state.liked.contains(now.id)) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
                        contentDescription = "Like",
                        tint = if (state.liked.contains(now.id)) Accent2 else Muted,
                    )
                }
            }
            Spacer(Modifier.height(26.dp))
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(26.dp)) {
                IconButton(onClick = vm::previous) {
                    Icon(Icons.Filled.SkipPrevious, contentDescription = "Previous", tint = Color.White)
                }
                FilledIconButton(
                    onClick = vm::togglePlay,
                    modifier = Modifier.size(62.dp),
                    colors = IconButtonDefaults.filledIconButtonColors(containerColor = Color.White),
                ) {
                    Icon(
                        if (state.playing) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                        contentDescription = "Play/pause",
                        tint = Bg,
                        modifier = Modifier.size(30.dp),
                    )
                }
                IconButton(onClick = vm::next) {
                    Icon(Icons.Filled.SkipNext, contentDescription = "Next", tint = Color.White)
                }
            }
            Spacer(Modifier.height(20.dp))
            Text(
                "${state.index + 1} of ${state.queue.size} in queue · shared with your PC",
                color = Muted,
                fontSize = 11.sp,
            )
        }
    }
}

@Composable
private fun AuthSheet(
    onClose: () -> Unit,
    onSubmit: (String, String, String?, (String?) -> Unit) -> Unit,
) {
    var mode by remember { mutableStateOf("login") }
    var email by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }

    Surface(color = Surface1, modifier = Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().padding(24.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onClose) { Text("×", color = Color.White, fontSize = 24.sp) }
                Spacer(Modifier.weight(1f))
            }
            Spacer(Modifier.height(12.dp))
            Text(
                if (mode == "login") "Sign in to BANU" else "Create your account",
                color = Color.White,
                fontSize = 24.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                "Likes, playlists and history, synced between phone and PC.",
                color = Muted,
                fontSize = 13.sp,
            )
            Spacer(Modifier.height(22.dp))
            if (mode == "signup") {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text("Name") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(10.dp))
            }
            OutlinedTextField(
                value = email,
                onValueChange = { email = it },
                label = { Text("Email") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(10.dp))
            OutlinedTextField(
                value = password,
                onValueChange = { password = it },
                label = { Text("Password") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                modifier = Modifier.fillMaxWidth(),
            )
            error?.let {
                Spacer(Modifier.height(8.dp))
                Text(it, color = Color(0xFFFF8FA3), fontSize = 12.sp)
            }
            Spacer(Modifier.height(18.dp))
            Button(
                onClick = {
                    error = null
                    onSubmit(email, password, if (mode == "signup") name else null) { err ->
                        if (err == null) onClose() else error = err
                    }
                },
                modifier = Modifier.fillMaxWidth().height(46.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Accent),
                shape = RoundedCornerShape(23.dp),
            ) {
                Text(if (mode == "login") "Sign in" else "Create account")
            }
            Spacer(Modifier.height(12.dp))
            TextButton(onClick = { mode = if (mode == "login") "signup" else "login" }) {
                Text(
                    if (mode == "login") "New here? Create an account" else "Already have an account? Sign in",
                    color = Accent,
                    fontSize = 13.sp,
                )
            }
        }
    }
}

@Composable
private fun ErrorBanner(msg: String, onRetry: () -> Unit, modifier: Modifier = Modifier) {
    Surface(color = Color(0xFF2A1520), modifier = modifier.fillMaxWidth().padding(12.dp), shape = RoundedCornerShape(12.dp)) {
        Row(Modifier.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(msg, color = Color(0xFFFF8FA3), fontSize = 12.sp, modifier = Modifier.weight(1f))
            TextButton(onClick = onRetry) { Text("Retry", color = Color.White) }
        }
    }
}

/* Small helper so screens can play a single track. */
private fun BanuViewModel.playSingle(track: Track) = play(listOf(track), 0)
