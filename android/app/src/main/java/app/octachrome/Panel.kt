package app.octachrome

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import kotlin.math.min
import kotlin.math.sqrt

/** What `Native.status` says (crates/octachrome-android/src/panel.rs). Empty until something has been played. */
class Status(text: String?) {
    private val lines = text.orEmpty().lineSequence().filter { '=' in it }.associate { it.substringBefore('=') to it.substringAfter('=') }

    class Track(val colour: Int, val muted: Boolean, val level: Float, val name: String)

    val known get() = lines.isNotEmpty()
    val playing get() = lines["playing"] == "1"
    val bpm get() = lines["bpm"]?.toFloatOrNull() ?: 0f
    /** 96 to the quarter note, from the start. */
    val tick get() = lines["tick"]?.toLongOrNull() ?: 0
    val load get() = lines["load"]?.toIntOrNull() ?: 0
    val gaps get() = lines["gaps"]?.toIntOrNull() ?: 0
    val noSound get() = lines["no_sound"]
    val midiOut get() = lines["midi_out"] == "1"
    val midiIn get() = lines["midi_in"] == "1"
    val tracks = (0 until 8).map { i ->
        val f = lines["track$i"].orEmpty().split('|', limit = 4)
        if (f.size < 4) Track(colour("faint"), false, 0f, "")
        else Track(hex(f[0]) ?: colour("faint"), f[1] == "1", f[2].toFloatOrNull() ?: 0f, f[3])
    }

    /** A base colour of the theme the MK3 has; until it is known, those of chrome (docs/design.md §2.2). */
    fun colour(name: String) = lines[name]?.let(::hex) ?: CHROME.getValue(name)

    private fun hex(text: String) = text.toIntOrNull(16)?.let { it or (0xFF shl 24) }

    private companion object {
        val CHROME = mapOf(
            "fg" to 0xFFEEF0F5.toInt(), "dim" to 0xFF80858F.toInt(), "faint" to 0xFF454953.toInt(),
            "panel" to 0xFF1E2127.toInt(), "rec" to 0xFFFF2244.toInt(),
        )
    }
}

/** The screen of the app. It shows how it is going and never plays: everything is played on the MK3. */
class Panel(context: Context, reconnect: () -> Unit, quit: () -> Unit) : ScrollView(context) {
    private val density = resources.displayMetrics.density
    private val light = Typeface.createFromAsset(context.assets, "Jost-Light.ttf")
    private val regular = Typeface.createFromAsset(context.assets, "Jost-Regular.ttf")

    private val title = text(34f, light)
    private val hint = text(16f, regular)
    private val tempo = text(62f, light)
    private val bpm = text(16f, regular).apply { setText(R.string.bpm) }
    private val beat = Beat(context)
    private val position = text(16f, regular)
    private val keys = Keys(context, light, regular)
    private val info = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
    private val detail = text(11f, regular)
    private val again = button(R.string.reconnect, reconnect)
    private val end = button(R.string.quit, quit)

    init {
        // Two columns where they fit; one on a phone held upright or on a small screen.
        val wide = resources.configuration.screenWidthDp >= 680
        isFillViewport = true
        setBackgroundColor(Color.BLACK)
        val music = row(tempo, bpm.apply { setPadding(px(8), 0, 0, px(12)) }).apply { gravity = Gravity.BOTTOM }
        val now = column(title, hint, space(16), music, beat, position)
        val buttons = row(again, space(12), end)
        val page = if (wide) {
            val left = column(now, filler(), buttons)
            val right = column(keys, space(20), info, filler(), detail)
            row().apply {
                addView(left, LinearLayout.LayoutParams(0, MATCH, 4f))
                addView(space(32))
                addView(right, LinearLayout.LayoutParams(0, MATCH, 5f))
            }
        } else {
            column(now, space(20), keys, space(20), buttons, space(20), info, space(12), detail)
        }
        page.setPadding(px(28), px(24), px(28), px(24))
        addView(page, LayoutParams(MATCH, MATCH))
        beat.layoutParams = LinearLayout.LayoutParams(px(120), px(24))
        keys.layoutParams = LinearLayout.LayoutParams(MATCH, WRAP)
    }

    /** `rows` are the facts under the keys, name and value: whatever is worth showing next is one more. */
    fun show(head: String, about: String, s: Status, sounding: Boolean, rows: List<Pair<String, String>>, small: String, canReconnect: Boolean) {
        val (fg, dim, faint) = listOf(s.colour("fg"), s.colour("dim"), s.colour("faint"))
        title.set(head, fg)
        hint.set(about, dim)
        val music = if (s.known) VISIBLE else GONE
        for (v in listOf(tempo, bpm, beat, position, keys, info)) v.visibility = music
        tempo.set(if (s.bpm % 1f == 0f) "%.0f".format(s.bpm) else "%.1f".format(s.bpm), if (sounding) fg else dim)
        bpm.setTextColor(dim)
        val quarter = s.tick / 96
        position.set(resources.getString(R.string.position, quarter / 4 + 1, quarter % 4 + 1), dim)
        beat.show(if (sounding) (quarter % 4).toInt() else -1, fg, faint)
        keys.show(s, sounding)
        while (info.childCount < rows.size) info.addView(row(text(16f, regular).also { it.width = px(110) }, text(16f, regular)).apply { setPadding(0, px(3), 0, px(3)) })
        rows.forEachIndexed { i, (name, value) ->
            val r = info.getChildAt(i) as LinearLayout
            (r.getChildAt(0) as TextView).set(name, dim)
            (r.getChildAt(1) as TextView).set(value, fg)
        }
        detail.set(small, faint)
        // Like the buttons of the MK3: lit only if it does something now.
        again.look(s, canReconnect)
        end.look(s, true)
    }

    private fun TextView.set(value: String, colour: Int) {
        if (text.toString() != value) text = value
        if (currentTextColor != colour) setTextColor(colour)
    }

    private fun TextView.look(s: Status, works: Boolean) {
        isEnabled = works
        setTextColor(s.colour(if (works) "fg" else "faint"))
        (background as GradientDrawable).setColor(s.colour("panel"))
    }

    private fun px(dp: Int) = (dp * density).toInt()
    private fun text(size: Float, face: Typeface) = TextView(context).apply { textSize = size; typeface = face; includeFontPadding = false }
    private fun space(dp: Int) = View(context).apply { layoutParams = LinearLayout.LayoutParams(px(dp), px(dp)) }
    private fun filler() = View(context).apply { layoutParams = LinearLayout.LayoutParams(0, 0, 1f) }
    private fun column(vararg views: View) = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL; views.forEach(::addView) }
    private fun row(vararg views: View) = LinearLayout(context).apply { views.forEach(::addView) }

    private fun button(label: Int, action: () -> Unit) = text(18f, regular).apply {
        setText(label)
        maxLines = 1
        gravity = Gravity.CENTER
        minHeight = px(48)
        setPadding(px(24), 0, px(24), 0)
        background = GradientDrawable().apply { cornerRadius = 24 * density }
        setOnClickListener { action() }
    }

    private companion object {
        const val MATCH = LinearLayout.LayoutParams.MATCH_PARENT
        const val WRAP = LinearLayout.LayoutParams.WRAP_CONTENT
    }
}

/** The four beats of the bar; the one that sounds is lit. */
private class Beat(context: Context) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private var state = Triple(-1, 0, 0)

    fun show(now: Int, on: Int, off: Int) {
        if (state != Triple(now, on, off)) {
            state = Triple(now, on, off)
            invalidate()
        }
    }

    override fun onDraw(canvas: Canvas) {
        val r = height / 6f
        for (i in 0 until 4) {
            paint.color = if (i == state.first) state.second else state.third
            canvas.drawCircle(r + i * r * 5, height / 2f, r, paint)
        }
    }
}

/** The eight tracks as the MK3 has them on its group keys, four and four. Each lights up with its own sound. */
private class Keys(context: Context, light: Typeface, regular: Typeface) : View(context) {
    private val density = resources.displayMetrics.density
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val letter = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = light; textSize = 26 * density }
    private val name = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = regular; textSize = 13 * density }
    private var status = Status(null)
    private val shown = FloatArray(8)

    fun show(s: Status, sounding: Boolean) {
        status = s
        for (i in 0 until 8) {
            val t = s.tracks[i]
            // The square root, because the ear and the eye hear and see small levels larger than they are.
            val now = if (sounding && !t.muted) sqrt(t.level) else 0f
            shown[i] = maxOf(now, shown[i] * 0.75f)
        }
        invalidate()
    }

    override fun onMeasure(widthSpec: Int, heightSpec: Int) {
        val w = MeasureSpec.getSize(widthSpec)
        // As wide as they fit, and never so low that the letter falls on the name.
        val key = ((w - 3 * GAP * density) / 4 * 0.62f).coerceIn(64 * density, 96 * density)
        setMeasuredDimension(w, (2 * key + GAP * density).toInt())
    }

    override fun onDraw(canvas: Canvas) {
        val gap = GAP * density
        val (w, h) = Pair((width - 3 * gap) / 4, (height - gap) / 2)
        for ((i, t) in status.tracks.withIndex()) {
            val (x, y) = Pair(i % 4 * (w + gap), i / 4 * (h + gap))
            val r = 8 * density
            fill.color = status.colour("panel")
            canvas.drawRoundRect(x, y, x + w, y + h, r, r, fill)
            fill.color = t.colour
            fill.alpha = (min(shown[i], 1f) * 200).toInt()
            canvas.drawRoundRect(x, y, x + w, y + h, r, r, fill)
            // On a lit key the letter would disappear in its own colour: white, or black on the light ones.
            val lit = if (shown[i] <= 0.35f) null else if (Color.luminance(t.colour) > 0.6f) Color.BLACK else status.colour("fg")
            letter.color = lit ?: if (t.muted) status.colour("faint") else t.colour
            canvas.drawText(('a' + i).toString(), x + 10 * density, y + 28 * density, letter)
            name.color = lit ?: status.colour(if (t.muted) "faint" else "dim")
            val fits = name.breakText(t.name, true, w - 16 * density, null)
            canvas.drawText(t.name, 0, fits, x + 10 * density, y + h - 10 * density, name)
        }
    }

    private companion object {
        const val GAP = 8
    }
}
