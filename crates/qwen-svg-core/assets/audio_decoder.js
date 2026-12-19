/**
 * Qwen-SVG CodeAudio Decoder
 *
 * Reconstructs audio waveform from cosine coefficients and noise bands.
 * Based on the C-DCT (Modified Discrete Cosine Transform) encoding.
 *
 * Usage:
 *   const decoder = new CodeAudioDecoder(svgElement);
 *   const audioBuffer = await decoder.decode();
 *   // Play with Web Audio API
 */

class CodeAudioDecoder {
    constructor(svgElement) {
        this.svg = svgElement;
        this.sampleRate = parseInt(svgElement.getAttribute('data-qwen-sample-rate') || '16000');
        this.windowMs = parseFloat(svgElement.getAttribute('data-qwen-window-ms') || '64');
        this.hopMs = parseFloat(svgElement.getAttribute('data-qwen-hop-ms') || '32');

        this.windowSize = Math.max(2, Math.round(this.sampleRate * this.windowMs / 1000));
        this.hopSize = Math.max(1, Math.round(this.sampleRate * this.hopMs / 1000));

        this.audioContext = null;
        this.sineWindow = this.createSineWindow();

        this.cosines = [];
        this.bands = [];

        this.parseSvg();
    }

    parseSvg() {
        // Parse cosine windows, inheriting base gainDb from enclosing <g gainDb="..."> blocks.
        const cosineElements = this.svg.querySelectorAll('cosine');
        cosineElements.forEach(el => {
            const at = this.parseTime(el.getAttribute('at'));
            const group = el.closest ? el.closest('g[gainDb]') : null;
            const baseGainDb = group ? parseFloat(group.getAttribute('gainDb') || '0') : 0;
            const gainOffsetDb = parseFloat(el.getAttribute('gainOffsetDb') || '0');
            const binsStr = el.getAttribute('bins') || '';

            const bins = [];
            binsStr.trim().split(/\s+/).filter(Boolean).forEach(token => {
                const colonIdx = token.indexOf(':');
                if (colonIdx === -1) return;
                const startIndex = parseInt(token.slice(0, colonIdx), 10);
                if (!Number.isFinite(startIndex)) return;
                const coeffs = token.slice(colonIdx + 1).split(',');
                coeffs.forEach((coeffStr, offset) => {
                    const coefficient = parseInt(coeffStr, 10);
                    if (Number.isFinite(coefficient)) {
                        bins.push({ index: startIndex + offset, coefficient });
                    }
                });
            });

            this.cosines.push({ at, gainDb: baseGainDb + gainOffsetDb, bins });
        });

        // Parse band windows
        const bandElements = this.svg.querySelectorAll('band');
        bandElements.forEach(el => {
            const at = this.parseTime(el.getAttribute('at'));
            const gainDb = parseFloat(el.getAttribute('gainDb') || '0');
            const envelopeStr = el.getAttribute('envelope') || '';

            const envelope = envelopeStr.trim().split(/\s+/).filter(Boolean).map(pair => {
                const [index, energy] = pair.split(':');
                return { index: parseInt(index, 10), energy: parseFloat(energy) };
            }).filter(b => Number.isFinite(b.index) && Number.isFinite(b.energy));

            this.bands.push({ at, gainDb, envelope });
        });

        // Sort by time
        this.cosines.sort((a, b) => a.at - b.at);
        this.bands.sort((a, b) => a.at - b.at);
    }

    parseTime(str) {
        if (!str) return 0;
        if (str.endsWith('ms')) return parseFloat(str) / 1000;
        if (str.endsWith('s')) return parseFloat(str);
        if (str.endsWith('min')) return parseFloat(str) * 60;
        if (str.endsWith('h')) return parseFloat(str) * 3600;
        return parseFloat(str);
    }

    getAudioContext() {
        if (!this.audioContext) {
            const AudioContextClass = window.AudioContext || window.webkitAudioContext;
            if (!AudioContextClass) {
                throw new Error('Web Audio API is not available in this environment');
            }
            this.audioContext = new AudioContextClass({
                sampleRate: this.sampleRate
            });
        }
        return this.audioContext;
    }

    createSineWindow() {
        // MDCT sine window from Qwen-SVG tech report Eq. (2): w[r] = sin(pi * (r + 0.5) / (2N)).
        const window = new Float32Array(this.windowSize);
        const twoN = this.windowSize;
        for (let r = 0; r < this.windowSize; r++) {
            window[r] = Math.sin(Math.PI * (r + 0.5) / twoN);
        }
        return window;
    }

    overlapAdd(data, startSample, frame) {
        for (let r = 0; r < frame.length; r++) {
            const idx = startSample + r;
            if (idx < 0 || idx >= data.length) continue;
            data[idx] += frame[r];
        }
    }

    async decode() {
        const audioContext = this.getAudioContext();

        // Calculate total duration (add one hop for MDCT leading-hop trim).
        let maxTime = 0;
        const frameDuration = this.windowMs / 1000;
        this.cosines.forEach(c => { maxTime = Math.max(maxTime, c.at + frameDuration); });
        this.bands.forEach(b => { maxTime = Math.max(maxTime, b.at + frameDuration); });

        const rawSamples = Math.max(this.hopSize + 1, Math.ceil(maxTime * this.sampleRate));
        const output = new Float32Array(rawSamples);

        // Synthesize each C-DCT (MDCT) cosine frame (Eq. 1-3).
        for (const cosine of this.cosines) {
            this.synthesizeWindow(output, cosine);
        }

        // Add background noise bands.
        for (const band of this.bands) {
            this.addNoiseBand(output, band);
        }

        // Discard one leading hop per Eq. (2) and apply peak limiting.
        const trimmedLength = Math.max(1, rawSamples - this.hopSize);
        let peak = 0;
        for (let i = 0; i < trimmedLength; i++) {
            const abs = Math.abs(output[i + this.hopSize]);
            if (abs > peak) peak = abs;
        }
        const scale = peak > 1.0 ? 1.0 / peak : 1.0;

        const audioBuffer = audioContext.createBuffer(1, trimmedLength, this.sampleRate);
        const channelData = audioBuffer.getChannelData(0);
        for (let i = 0; i < trimmedLength; i++) {
            channelData[i] = output[i + this.hopSize] * scale;
        }

        return audioBuffer;
    }

    synthesizeWindow(data, cosine) {
        const startSample = Math.round(cosine.at * this.sampleRate);
        const frame = new Float32Array(this.windowSize);
        const n = this.hopSize;
        const gain = Math.pow(10, cosine.gainDb / 20);
        const phaseOffset = n / 2;

        for (const bin of cosine.bins) {
            // Qwen-SVG q9 dequantization (Eq. 3): sgn(q) * 10^(g_m/20) * (|q|/9)^2.
            const q = bin.coefficient;
            const norm = Math.abs(q) / 9.0;
            const weight = Math.sign(q) * gain * norm * norm;
            const kFactor = bin.index + 0.5;

            for (let r = 0; r < this.windowSize; r++) {
                frame[r] += this.sineWindow[r] * weight *
                    Math.cos((Math.PI / n) * (r + 0.5 + phaseOffset) * kFactor);
            }
        }

        this.overlapAdd(data, startSample, frame);
    }

    addNoiseBand(data, band) {
        const startSample = Math.round(band.at * this.sampleRate);
        const frame = new Float32Array(this.windowSize);
        const gain = Math.pow(10, band.gainDb / 20);

        const phases = band.envelope.map(() => Math.random() * 2 * Math.PI);

        band.envelope.forEach((bin, index) => {
            const freq = (bin.index + 0.5) * this.sampleRate / this.windowSize;
            const phase = phases[index];

            for (let r = 0; r < this.windowSize; r++) {
                const t = (startSample + r) / this.sampleRate;
                frame[r] += this.sineWindow[r] * bin.energy * gain *
                    Math.sin(2 * Math.PI * freq * t + phase);
            }
        });

        this.overlapAdd(data, startSample, frame);
    }

    // Play the decoded audio
    async play() {
        const audioContext = this.getAudioContext();
        if (audioContext.state === 'suspended') {
            await audioContext.resume();
        }
        const buffer = await this.decode();
        const source = audioContext.createBufferSource();
        source.buffer = buffer;
        source.connect(audioContext.destination);
        source.start(0);
        return source;
    }
}

// Auto-initialize on SVG click (for demo)
if (typeof document !== 'undefined') {
    document.addEventListener('DOMContentLoaded', () => {
        const svgElements = document.querySelectorAll('svg[data-qwen-code-audio="true"]');
        svgElements.forEach(svg => {
            svg.style.cursor = 'pointer';
            // Create decoder once per SVG element
            const decoder = new CodeAudioDecoder(svg);
            svg.addEventListener('click', async () => {
                await decoder.play();
            });
        });
    });
}

// Export for module usage
if (typeof module !== 'undefined' && module.exports) {
    module.exports = CodeAudioDecoder;
}
