import type { GlossaryCategoryMeta, GlossaryEntry, GlossaryTermId } from './types';

/** Ordered list of glossary categories used for filtering and grouping. */
export const GLOSSARY_CATEGORIES: readonly GlossaryCategoryMeta[] = [
  {
    id: 'training-load',
    label: 'Training Load & Form',
    description:
      'Workload balance, fitness accumulation, fatigue decay, and daily stress budgeting.',
  },
  {
    id: 'physiology',
    label: 'Recovery & Physiology',
    description:
      'Autonomic baselines, sleep balance, energy reserves, and daily readiness signals.',
  },
  {
    id: 'performance',
    label: 'Benchmarks & Zones',
    description: 'Aerobic capacity, threshold benchmarks, power metrics, and intensity zones.',
  },
] as const;

const GLOSSARY_RECORD = {
  acwr: {
    id: 'acwr',
    shortLabel: 'ACWR',
    fullName: 'Acute:Chronic Workload Ratio',
    category: 'training-load',
    unit: 'ratio',
    aliases: ['acute chronic workload ratio', 'workload ramp', 'load ratio', 'injury risk'],
    briefSummary:
      'Compares your recent 7-day average daily training load against your 28-day rolling baseline to spot sudden workload spikes.',
    briefImpacts:
      'Rapid jumps in weekly mileage or intensity, returning from a layoff, or stacking hard sessions.',
    briefRelevance:
      '0.80–1.30 is the productive sweet spot; above 1.50 signals high overreaching and injury risk.',
    detailedExplanation: [
      'Acute:Chronic Workload Ratio (ACWR) divides your short-term ("acute", 7-day rolling) average daily training load by your medium-term ("chronic", 28-day rolling) average daily load. It answers a simple question: how hard are you training this week compared to what your body has adapted to over the last month?',
      'Because ACWR uses rolling averages rather than exponential decay, it can occasionally look calmer or sharper than TSB/ATL/CTL right after a single huge workout or a rest week. Reading ACWR alongside CTL, ATL, and HRV gives the clearest picture of whether a workload ramp is sustainable.',
    ],
    impactFactors: [
      'Sudden increases in weekly duration, distance, or high-intensity interval volume',
      'Returning to normal training too abruptly after illness, travel, or an off-week (low 28-day chronic denominator)',
      'Back-to-back high-TSS sessions across parallel plans (e.g., hard run + heavy lower-body strength)',
      'Extended taper or recovery weeks, which intentionally drop ACWR below 0.80 before a race',
    ],
    interpretationBands: [
      {
        range: '< 0.80',
        label: 'Underload',
        meaning:
          'Recent load is well below baseline — expected during taper or recovery; prolonged underload reduces conditioning.',
        tone: 'info',
      },
      {
        range: '0.80 – 1.30',
        label: 'Sweet Spot',
        meaning:
          'Sustainable overload zone that builds aerobic and muscular capacity with low injury risk.',
        tone: 'ready',
      },
      {
        range: '> 1.30 – 1.50',
        label: 'Caution',
        meaning:
          'Load is ramping aggressively — monitor HRV, RHR, and soreness before adding more intensity.',
        tone: 'caution',
      },
      {
        range: '> 1.50',
        label: 'High Risk',
        meaning:
          'Workload spike significantly outpaces tissue adaptation — downgrade intensity or insert rest.',
        tone: 'rest',
      },
    ],
    formulaNote:
      'ACWR = 7-day rolling daily average load ÷ 28-day rolling daily average load (equivalently, 7-day total ÷ [28-day total ÷ 4]; requires ~28 days of history for full stability).',
    relatedIds: ['atl', 'ctl', 'tsb', 'tss'],
  },
  ctl: {
    id: 'ctl',
    shortLabel: 'CTL',
    fullName: 'Chronic Training Load (Fitness)',
    category: 'training-load',
    unit: 'TSS/day',
    aliases: ['fitness', 'chronic training load', 'pmc', 'performance management chart'],
    briefSummary:
      'An exponentially weighted ~42-day average of daily training load representing your durable aerobic fitness base.',
    briefImpacts:
      'Consistent weekly training volume over 4–8 weeks raises CTL; extended rest, illness, or off-weeks cause gradual decay.',
    briefRelevance:
      'Higher CTL means greater capacity to absorb long workouts and race demands — sustainable growth is typically 3–7 points/week.',
    detailedExplanation: [
      'Chronic Training Load (CTL) models your long-term physiological adaptation using an exponentially weighted moving average (EWMA) with a 42-day time constant. Today’s workout nudges CTL only slightly, while weeks of steady training steadily raise your ceiling.',
      'In the Performance Management Chart (PMC), CTL is commonly labeled "Fitness." It does not measure raw speed by itself, nor does it guarantee race-day freshness — you still need to shed short-term fatigue (ATL) to express your CTL.',
    ],
    impactFactors: [
      'Consistent week-over-week training load (TSS) across all sports',
      'Progressive aerobic volume builds over 6–12 week training blocks',
      'Time off due to injury, illness, or taper (CTL decays more slowly than ATL, preserving fitness during a 1–2 week taper)',
      'Accuracy of your threshold anchors (FTP, threshold pace, max/threshold HR) used to score workout TSS',
    ],
    interpretationBands: [
      {
        range: '+3 to +7 / wk',
        label: 'Sustainable Build',
        meaning: 'Productive ramp rate for most endurance athletes without excessive injury risk.',
        tone: 'ready',
      },
      {
        range: '> +7 / wk',
        label: 'Aggressive Ramp',
        meaning: 'Rapid fitness chase that often outruns tendon and autonomic recovery.',
        tone: 'caution',
      },
      {
        range: 'Flat / Slight Dip',
        label: 'Maintenance or Taper',
        meaning: 'Normal during recovery weeks and pre-race tapers while shedding ATL.',
        tone: 'info',
      },
    ],
    formulaNote: 'CTL_today = CTL_yesterday + (TSS_today − CTL_yesterday) × (1 − e^(−1/42))',
    relatedIds: ['atl', 'tsb', 'tss', 'acwr'],
  },
  atl: {
    id: 'atl',
    shortLabel: 'ATL',
    fullName: 'Acute Training Load (Fatigue)',
    category: 'training-load',
    unit: 'TSS/day',
    aliases: ['fatigue', 'acute training load', 'short term load', 'pmc'],
    briefSummary:
      'An exponentially weighted ~7-day average of daily training load capturing short-term muscular and metabolic fatigue.',
    briefImpacts:
      'Long endurance sessions, high-intensity intervals, and stacked multi-plan days spike ATL quickly; easy or rest days drop it rapidly.',
    briefRelevance:
      'Comparing ATL to CTL reveals whether recent strain exceeds your long-term conditioning and predicts when you need recovery.',
    detailedExplanation: [
      'Acute Training Load (ATL) tracks your recent physiological strain using an exponentially weighted moving average (EWMA) with a 7-day time constant. Because the window is short, a single big long run or tough interval block moves ATL noticeably right away.',
      'High ATL is not automatically bad — productive training blocks intentionally push ATL above CTL to stimulate adaptation. The goal is to keep ATL spikes controlled relative to your CTL and back off when recovery signals (HRV, RHR, sleep) show strain.',
    ],
    impactFactors: [
      'Recent 3–7 day workout volume and intensity (high-TSS sessions weight heavily)',
      'Back-to-back quality sessions or stacked primary + supporting plan workouts',
      'Rest days and easy Zone 2 recovery sessions, which let ATL decay rapidly',
      'Race efforts or breakthrough long sessions that temporarily double normal daily load',
    ],
    interpretationBands: [
      {
        range: 'ATL < CTL',
        label: 'Recovering / Fresh',
        meaning:
          'Recent fatigue is lower than your chronic base — body is shedding strain and absorbing prior work.',
        tone: 'ready',
      },
      {
        range: 'ATL 1.0–1.25× CTL',
        label: 'Productive Overload',
        meaning:
          'Healthy build-phase fatigue driving adaptation when paired with solid sleep and HRV.',
        tone: 'info',
      },
      {
        range: 'ATL > 1.25× CTL',
        label: 'Heavy Fatigue',
        meaning:
          'Acute strain substantially exceeds chronic fitness — high risk of non-functional overreaching if sustained.',
        tone: 'caution',
      },
    ],
    formulaNote: 'ATL_today = ATL_yesterday + (TSS_today − ATL_yesterday) × (1 − e^(−1/7))',
    relatedIds: ['ctl', 'tsb', 'acwr', 'tss'],
  },
  tsb: {
    id: 'tsb',
    shortLabel: 'TSB',
    fullName: 'Training Stress Balance (Form)',
    category: 'training-load',
    unit: 'points',
    aliases: ['form', 'freshness', 'training stress balance', 'pmc'],
    briefSummary: 'Your net freshness score, calculated as Fitness minus Fatigue (CTL − ATL).',
    briefImpacts:
      'Driven directly by the gap between long-term CTL and short-term ATL; tapering pushes TSB positive while hard training pushes it negative.',
    briefRelevance:
      '−11 to −30 is normal during build blocks; below −30 warns of overreaching; +5 to +25 is ideal for peak race freshness.',
    detailedExplanation: [
      'Training Stress Balance (TSB) subtracts your short-term fatigue (ATL) from your long-term fitness (CTL). Negative TSB means you are carrying more recent fatigue than long-term conditioning; positive TSB means fatigue has dissipated faster than fitness, leaving you fresh.',
      'Note that TSB uses exponentially weighted averages (7-day vs 42-day), whereas ACWR uses rolling averages (7-day vs 28-day). When you come off a rest period and log two big days, TSB can plunge sharply negative even while ACWR still looks moderate — both lenses together protect you from blind spots.',
    ],
    impactFactors: [
      'Short-term spikes in ATL immediately push TSB deeper into negative territory',
      'Recovery weeks and pre-race tapers allow ATL to fall faster than CTL, lifting TSB positive',
      'Very low starting CTL amplifies negative swings from a single moderate workout',
    ],
    interpretationBands: [
      {
        range: '> +25',
        label: 'Transition / Detraining',
        meaning:
          'Very fresh, often after extended rest; staying here too long gradually erodes fitness.',
        tone: 'info',
      },
      {
        range: '+5 to +25',
        label: 'Fresh / Race Ready',
        meaning: 'Prime window for A-priority races and benchmark time trials.',
        tone: 'ready',
      },
      {
        range: '−10 to +4',
        label: 'Grey / Maintenance',
        meaning: 'Balanced workload suitable for recovery weeks, maintenance, or B-races.',
        tone: 'neutral',
      },
      {
        range: '−30 to −11',
        label: 'Optimal Build',
        meaning: 'Productive training strain where fitness grows most reliably.',
        tone: 'info',
      },
      {
        range: '< −30',
        label: 'High Fatigue',
        meaning:
          'Deep fatigue accumulation — prioritize sleep, easy aerobic work, or a deload week.',
        tone: 'rest',
      },
    ],
    formulaNote:
      'TSB = CTL − ATL (TrainingPeaks canonical PMC uses CTL_yesterday − ATL_yesterday for start-of-day freshness).',
    relatedIds: ['ctl', 'atl', 'acwr', 'tss'],
  },
  tss: {
    id: 'tss',
    shortLabel: 'TSS',
    fullName: 'Training Stress Score',
    category: 'training-load',
    unit: 'points',
    aliases: ['training load', 'daily load', 'trimp', 'load budget', 'training stress score'],
    briefSummary:
      'Quantifies the total physiological cost of a workout by combining its duration and intensity relative to your threshold.',
    briefImpacts:
      'Workout duration, intensity (power, pace, or heart rate vs threshold), and climbs or surges.',
    briefRelevance:
      'Provides a single load currency (100 TSS ≈ 1 hour all-out at threshold) used to budget daily training and power CTL, ATL, TSB, and ACWR.',
    detailedExplanation: [
      'Training Stress Score (TSS) normalizes every workout — whether a 35-minute recovery jog, a 90-minute tempo ride, or a strength session — onto a shared physiological stress scale. By definition, one hour spent at your Functional Threshold Power (FTP) or lactate threshold pace equals 100 TSS.',
      'When power or graded pace is unavailable, Switchback derives an equivalent load score from heart-rate TRIMP or session duration and intensity so your multi-sport load budget remains unified across running, cycling, swimming, and strength.',
    ],
    impactFactors: [
      'Duration of active work (longer sessions accumulate load linearly)',
      'Intensity relative to threshold (intensity scales load quadratically — hard intervals cost far more per minute than Zone 2)',
      'Environmental and terrain stress (steep climbs, heat, or high heart-rate drift)',
    ],
    interpretationBands: [
      {
        range: '< 50 TSS',
        label: 'Light / Recovery',
        meaning: 'Easy aerobic or mobility session; typically recovered within 24 hours.',
        tone: 'ready',
      },
      {
        range: '50 – 100 TSS',
        label: 'Moderate Quality',
        meaning: 'Standard tempo, threshold, or mid-week aerobic workout; ~24–36 hours to absorb.',
        tone: 'info',
      },
      {
        range: '101 – 150 TSS',
        label: 'Heavy Session',
        meaning:
          'Long run, big ride, or race-pace simulation; plan easy/rest work the following day.',
        tone: 'caution',
      },
      {
        range: '> 150 TSS',
        label: 'Very Heavy / Race',
        meaning: 'Multi-hour endurance demand requiring 48–72+ hours of structured recovery.',
        tone: 'rest',
      },
    ],
    formulaNote: 'TSS = (Duration_sec × NP × IF) ÷ (FTP × 3600) × 100, where IF = NP ÷ FTP.',
    relatedIds: ['ctl', 'atl', 'tsb', 'acwr', 'np', 'ftp'],
  },
  hrv: {
    id: 'hrv',
    shortLabel: 'HRV',
    fullName: 'Heart Rate Variability',
    category: 'physiology',
    unit: 'ms',
    aliases: ['heart rate variability', 'rmssd', 'autonomic', 'overnight hrv'],
    briefSummary:
      'Millisecond variation between consecutive heartbeats measured overnight, reflecting autonomic nervous system recovery.',
    briefImpacts:
      'Heavy training, poor sleep, alcohol, oncoming illness, travel, and life stress suppress HRV; restorative sleep and recovery days restore it.',
    briefRelevance:
      'Always judged against your own 30-day rolling baseline — drops of 8–15%+ below baseline flag incomplete recovery.',
    detailedExplanation: [
      'Heart Rate Variability (HRV) measures tiny fluctuations in the time intervals between successive heartbeats (typically RMSSD in milliseconds during overnight sleep). Higher HRV relative to your personal norm generally indicates strong parasympathetic ("rest-and-digest") dominance and good recovery readiness, though an abrupt unusually high spike alongside heavy fatigue can occasionally indicate parasympathetic saturation.',
      'Absolute HRV numbers vary wildly from person to person based on genetics and age — comparing your value to someone else is meaningless. Switchback evaluates your nightly reading and 7-day moving average strictly against your own 30-day rolling baseline band.',
    ],
    impactFactors: [
      'Accumulated muscular and systemic training fatigue',
      'Sleep duration, sleep regularity, and deep/REM recovery quality',
      'Alcohol intake, late heavy meals, and dehydration',
      'Viral illness or immune stress (often drops 1–2 days before symptoms appear)',
      'Psychological stress, travel, jet lag, and altitude exposure',
    ],
    interpretationBands: [
      {
        range: 'Within 30d Band',
        label: 'Balanced',
        meaning: 'Autonomic system is absorbing current training load normally.',
        tone: 'ready',
      },
      {
        range: '−8% to −14% vs 30d',
        label: 'Caution',
        meaning: 'Early recovery strain — favor aerobic Zone 2 or trim high-intensity volume.',
        tone: 'caution',
      },
      {
        range: '≤ −15% vs 30d',
        label: 'Strained / Rest',
        meaning: 'Significant autonomic suppression — prioritize rest, sleep, and hydration.',
        tone: 'rest',
      },
    ],
    relatedIds: ['rhr', 'readiness-score', 'sleep-debt', 'daily-stress'],
  },
  rhr: {
    id: 'rhr',
    shortLabel: 'RHR',
    fullName: 'Resting Heart Rate',
    category: 'physiology',
    unit: 'bpm',
    aliases: ['resting heart rate', 'resting hr', 'heart rate baseline'],
    briefSummary:
      'Your lowest sustained heart rate during overnight rest, measured in beats per minute (bpm).',
    briefImpacts:
      'Aerobic fitness lowers RHR over months; acute fatigue, dehydration, illness, heat, alcohol, and poor sleep raise it overnight.',
    briefRelevance:
      'A sudden jump of +3 to +5 bpm above your 30-day baseline is an early warning sign of systemic stress or oncoming illness.',
    detailedExplanation: [
      'Resting Heart Rate (RHR) reflects how efficiently your heart pumps oxygenated blood at rest. As endurance training increases stroke volume, chronic RHR gradually trends downward over months.',
      'Day to day, RHR serves as an inverse partner to HRV: when your body is fighting inflammation, dehydration, heat strain, or an infection, your heart has to beat faster even while sleeping. A simultaneous RHR spike and HRV drop is one of the strongest indicators to swap intensity for rest.',
    ],
    impactFactors: [
      'Long-term aerobic conditioning (lowers baseline RHR)',
      'Acute training overload and incomplete overnight recovery',
      'Dehydration and elevated body temperature / fever',
      'Alcohol consumption, late meals, caffeine, and poor sleep',
      'Altitude exposure and acute psychological stress',
    ],
    interpretationBands: [
      {
        range: '≤ +2 bpm vs 30d',
        label: 'Normal Baseline',
        meaning: 'Cardiovascular recovery is on track for planned training.',
        tone: 'ready',
      },
      {
        range: '+3 to +4 bpm vs 30d',
        label: 'Elevated (Caution)',
        meaning: 'Mild systemic strain — keep efforts controlled and check hydration/sleep.',
        tone: 'caution',
      },
      {
        range: '≥ +5 bpm vs 30d',
        label: 'High Strain',
        meaning: 'Strong stress or illness signal — swap hard workouts for rest or light recovery.',
        tone: 'rest',
      },
    ],
    relatedIds: ['hrv', 'readiness-score', 'sleep-debt'],
  },
  'sleep-debt': {
    id: 'sleep-debt',
    shortLabel: 'Sleep Debt',
    fullName: '7-Day Cumulative Sleep Debt',
    category: 'physiology',
    unit: 'hours',
    aliases: ['sleep', 'sleep duration', 'sleep score', 'recovery sleep'],
    briefSummary:
      'Total hours of sleep missed relative to your nightly recovery need accumulated over the last 7 nights.',
    briefImpacts:
      'Short sleep nights, inconsistent bedtimes, travel/jet lag, late workouts, and fragmented sleep stages.',
    briefRelevance:
      'Tissue repair and hormonal recovery happen during deep sleep — ≥ 2.5h debt degrades readiness and ≥ 5h raises injury risk.',
    detailedExplanation: [
      'A single short night rarely derails performance on its own, but losing 45–60 minutes per night compounds rapidly across a week. Switchback tracks your rolling 7-day sleep debt alongside last night’s duration and sleep score to catch cumulative fatigue before it compromises immunity or form.',
      'During deep slow-wave sleep, your body releases growth hormone for muscle and tendon repair; during REM sleep, motor learning and neural freshness consolidate. Paying down sleep debt with earlier bedtimes or short afternoon naps directly accelerates recovery.',
    ],
    impactFactors: [
      'Total time asleep versus individual nightly baseline (~7.5–8.5 hours for endurance athletes)',
      'Late evening caffeine, alcohol, or high-intensity training close to bedtime',
      'Travel across time zones, early race starts, and work/family schedule shifts',
      'Bedroom temperature, light exposure, and overnight stress arousal',
    ],
    interpretationBands: [
      {
        range: '< 2.5 h',
        label: 'Well Rested',
        meaning: 'Sleep bank supports tissue repair and high-quality training.',
        tone: 'ready',
      },
      {
        range: '2.5 – 4.9 h',
        label: 'Moderate Debt',
        meaning:
          'Cumulative shortfall — prioritize an extra 30–60 minutes tonight and avoid stacking hard days.',
        tone: 'caution',
      },
      {
        range: '≥ 5.0 h',
        label: 'High Sleep Debt',
        meaning:
          'Impaired reaction time, elevated cortisol, and slower tissue repair — favor recovery.',
        tone: 'rest',
      },
    ],
    relatedIds: ['readiness-score', 'hrv', 'body-battery'],
  },
  'body-battery': {
    id: 'body-battery',
    shortLabel: 'Body Battery',
    fullName: 'Garmin Body Battery Energy Reserve',
    category: 'physiology',
    unit: '5–100',
    aliases: ['energy reserve', 'morning recharge', 'garmin body battery'],
    briefSummary:
      'A 5–100 composite energy reserve combining sleep recharge, overnight HRV, daytime stress, and physical activity.',
    briefImpacts:
      'Restorative sleep and calm periods recharge it; hard workouts, elevated daytime stress, and poor sleep drain it.',
    briefRelevance:
      'Waking up ≥ 65 supports hard sessions; waking below 45 suggests low reserves and favors easy Zone 2 or rest.',
    detailedExplanation: [
      'Body Battery synthesizes continuous HRV-derived stress, sleep quality, and activity load into a single 5–100 energy gauge (Garmin floors the scale at 5). Looking at both your morning peak value and overnight recharge (+chg) shows whether last night’s sleep genuinely replenished your reserves.',
      'Even if you slept 8 hours, alcohol, illness, or late stress can prevent Body Battery from climbing overnight — making it a practical early signal that recovery was shallow. Switchback applies training-oriented morning readiness thresholds on top of Garmin’s raw score.',
    ],
    impactFactors: [
      'Sleep duration and overnight autonomic calm (primary recharge window)',
      'Daytime physiological stress and work/life demands',
      'Workout intensity and total daily energy expenditure',
      'Illness, alcohol, or travel disrupting overnight recharge',
    ],
    interpretationBands: [
      {
        range: '65 – 100',
        label: 'Charged',
        meaning: 'Strong morning reserve ready to absorb quality training.',
        tone: 'ready',
      },
      {
        range: '45 – 64',
        label: 'Moderate',
        meaning: 'Workable energy — monitor pacing and avoid extending session volume.',
        tone: 'caution',
      },
      {
        range: '< 45',
        label: 'Depleted',
        meaning: 'Low reserve on waking — prioritize easy aerobic movement or full rest.',
        tone: 'rest',
      },
    ],
    relatedIds: ['daily-stress', 'sleep-debt', 'hrv', 'readiness-score'],
  },
  'daily-stress': {
    id: 'daily-stress',
    shortLabel: 'Daily Stress',
    fullName: '24-Hour Autonomic Stress Average',
    category: 'physiology',
    unit: '0–100',
    aliases: ['stress', 'autonomic load', 'stress avg'],
    briefSummary:
      'Your 24-hour average physiological stress level (0–100), estimated from HRV outside of active exercise.',
    briefImpacts:
      'Work pressure, travel, poor sleep, caffeine, post-workout recovery demand, and fighting off illness.',
    briefRelevance:
      'Your nervous system shares one recovery bucket — 24h averages ≥ 36 (elevated) or ≥ 50 (high) shrink how much hard training you can absorb.',
    detailedExplanation: [
      'Wearable daily stress measures sympathetic ("fight-or-flight") nervous system activation throughout your waking and sleeping hours (excluding active workouts). Because overnight rest pulls the 24-hour average down, Switchback’s daily-average bands (≥ 36 elevated, ≥ 50 high) are tighter than Garmin’s instantaneous stress bands.',
      'High non-training stress competes directly with workout adaptation. When 24-hour stress stays elevated for several days, scaling back high-intensity workouts keeps total life + training load sustainable.',
    ],
    impactFactors: [
      'Mental workload, deadlines, emotional strain, and travel logistics',
      'Post-exercise systemic recovery demand after very long or intense workouts',
      'Stimulants (caffeine), alcohol, dehydration, and immune response',
      'Insufficient downtime or restorative sleep between stressors',
    ],
    interpretationBands: [
      {
        range: '0 – 35',
        label: 'Calm / Balanced',
        meaning: 'Low 24-hour baseline autonomic load leaving ample room for training adaptation.',
        tone: 'ready',
      },
      {
        range: '36 – 49',
        label: 'Elevated',
        meaning: 'Noticeable off-training strain — avoid stacking intense sessions.',
        tone: 'caution',
      },
      {
        range: '≥ 50',
        label: 'High Stress',
        meaning: 'Heavy sympathetic activation — reduce training intensity and focus on recovery.',
        tone: 'rest',
      },
    ],
    relatedIds: ['body-battery', 'hrv', 'readiness-score'],
  },
  spo2: {
    id: 'spo2',
    shortLabel: 'SpO2',
    fullName: 'Blood Oxygen Saturation',
    category: 'physiology',
    unit: '%',
    aliases: ['pulse ox', 'oxygen saturation', 'spo2 saturation'],
    briefSummary:
      'Estimated percentage of oxygen-carrying hemoglobin in your bloodstream, measured overnight via optical pulse oximetry.',
    briefImpacts:
      'Altitude travel, respiratory illness, sleep breathing quality, and watch strap fit during sleep.',
    briefRelevance:
      'Typical healthy overnight readings sit at 96–100%; sustained dips below 96% (or < 94%) can flag altitude stress or respiratory fatigue.',
    detailedExplanation: [
      'SpO2 tracks how saturated your red blood cells are with oxygen, typically sampled overnight when movement is minimal. For athletes traveling to higher elevation, overnight SpO2 naturally drops for the first few days and rises back toward baseline as acclimatization progresses.',
      'Optical wrist readings are sensitive to loose straps or cold extremities, so single-night glitches are less meaningful than multi-night downward trends paired with elevated RHR or poor sleep.',
    ],
    impactFactors: [
      'Elevation / altitude exposure (lower ambient oxygen pressure)',
      'Respiratory infections, congestion, or asthma flare-ups',
      'Sleep position and sensor contact tightness on the wrist',
    ],
    interpretationBands: [
      {
        range: '96 – 100%',
        label: 'Normal',
        meaning: 'Healthy sea-level overnight oxygen saturation.',
        tone: 'ready',
      },
      {
        range: '94 – 95.9%',
        label: 'Mildly Low',
        meaning:
          'Common during initial altitude travel or mild congestion; watch multi-night trend.',
        tone: 'caution',
      },
      {
        range: '< 94%',
        label: 'Low',
        meaning:
          'Notable drop — confirm strap fit, allow altitude acclimatization, or seek medical advice if symptomatic.',
        tone: 'rest',
      },
    ],
    relatedIds: ['rhr', 'sleep-debt', 'vo2-max'],
  },
  'readiness-score': {
    id: 'readiness-score',
    shortLabel: 'Readiness',
    fullName: 'Daily Readiness Score',
    category: 'physiology',
    unit: '/ 100',
    aliases: ['readiness score', 'daily readiness', 'triage', 'recovery status'],
    briefSummary:
      'Switchback’s 0–100 daily recovery synthesis combining HRV, Resting HR, 7-day sleep debt, ACWR load balance, and active life events.',
    briefImpacts:
      'Overnight physiology relative to 30-day baselines, recent training load spikes, and logged life events like travel or illness.',
    briefRelevance:
      'Translates raw telemetry into a clear daily action (Ready, Caution, or Rest) and triggers adaptive plan proposals when strain piles up.',
    detailedExplanation: [
      'Instead of asking you to mentally weigh six competing metrics every morning, the Readiness Score fuses your physiological guardrails (HRV balance, Resting HR delta, Sleep Debt) with your training load trajectory (ACWR / TSB) and any logged life events.',
      'Deterministic overtraining guardrails enforce safety floors while AI triage evaluates multi-signal context and confidence — automatically proposing smart swaps (like trading threshold intervals for Zone 2) before fatigue snowballs into injury.',
    ],
    impactFactors: [
      'HRV percentage deviation from your 30-day baseline',
      'Resting HR elevation above your 30-day baseline',
      'Rolling 7-day sleep debt and overnight recharge',
      'ACWR workload ramp and acute fatigue (ATL/TSB)',
      'Logged life events (illness, travel, injury niggles, high work stress)',
    ],
    interpretationBands: [
      {
        range: 'Ready',
        label: 'Balanced',
        meaning: 'Recovery signals support executing today’s planned training load as scheduled.',
        tone: 'ready',
      },
      {
        range: 'Caution',
        label: 'Moderate Strain',
        meaning:
          'One or more guardrails flagged — consider downgrading intensity to aerobic Zone 2.',
        tone: 'caution',
      },
      {
        range: 'Rest',
        label: 'Overreaching Risk',
        meaning: 'Compounded physiological or load strain — swap today’s session for full rest.',
        tone: 'rest',
      },
    ],
    relatedIds: ['hrv', 'rhr', 'sleep-debt', 'acwr', 'tsb'],
  },
  'vo2-max': {
    id: 'vo2-max',
    shortLabel: 'VO2 Max',
    fullName: 'Maximal Oxygen Uptake',
    category: 'performance',
    unit: 'mL/kg/min',
    aliases: ['vo2', 'aerobic capacity', 'oxygen uptake', 'fitness age'],
    briefSummary:
      'The maximum volume of oxygen your body can take in and use per kilogram of body weight per minute during peak aerobic exercise.',
    briefImpacts:
      'Consistent Zone 2 aerobic volume, targeted high-intensity intervals (Z4–Z5), body composition, heat, and altitude.',
    briefRelevance:
      'Sets your upper aerobic ceiling — a strong predictor of endurance race potential and long-term cardiovascular health.',
    detailedExplanation: [
      'VO2 Max measures the combined efficiency of your lungs, heart, blood oxygen transport, and working muscle mitochondria at peak aerobic demand. Wearables estimate it from the relationship between external speed/power and heart rate during outdoor runs and power-metered rides.',
      'Because wearable estimates rely on heart-rate response, hot weather, hills, fatigue, or dehydration can cause temporary 1–2 point dips that do not reflect true fitness loss. Focus on the 30–90 day trend rather than single-workout fluctuations.',
    ],
    impactFactors: [
      'Total weekly aerobic volume (especially Zone 2 mitochondrial development)',
      'Structured threshold and VO2 Max intervals (3–5 min hard repeats)',
      'Body weight changes (denominator is per kg of body mass)',
      'Heat, humidity, altitude, and accumulated fatigue (affect HR-based estimates)',
    ],
    interpretationBands: [
      {
        range: 'Rising 30d Trend',
        label: 'Aerobic Gains',
        meaning:
          'Cardiovascular efficiency is improving — faster pace or higher watts at the same heart rate.',
        tone: 'ready',
      },
      {
        range: 'Stable',
        label: 'Maintained Ceiling',
        meaning:
          'Typical during base maintenance or when race specificity focuses on economy and durability.',
        tone: 'info',
      },
      {
        range: 'Sudden Dip',
        label: 'Check Environment / Fatigue',
        meaning: 'Often caused by heat, altitude, or high ATL rather than actual detraining.',
        tone: 'caution',
      },
    ],
    relatedIds: ['vdot', 'ftp', 'hr-zones', 'aerobic-te'],
  },
  vdot: {
    id: 'vdot',
    shortLabel: 'VDOT',
    fullName: 'Jack Daniels Running Fitness Index',
    category: 'performance',
    unit: 'index',
    aliases: ['daniels vdot', 'running fitness', 'riegel', 'race prediction'],
    briefSummary:
      'A practical running performance score derived from recent race or time-trial efforts, blending VO2 Max with running economy.',
    briefImpacts:
      'Recent qualifying race or hard effort times, running efficiency, pacing execution, and course elevation/weather.',
    briefRelevance:
      'Translates a benchmark performance into accurate training paces and projected finish times across 5K, 10K, Half Marathon, and Marathon.',
    detailedExplanation: [
      'Developed by exercise physiologist Jack Daniels, VDOT is a pseudo-VO2 Max index calculated directly from real running performances rather than a lab mask. Two runners with the same lab VO2 Max can have different VDOTs if one runs more economically — VDOT captures what you actually deliver on the road.',
      'Switchback pairs your current VDOT with Riegel endurance scaling to project equivalent race times and calibrate your Easy, Tempo, Threshold, and Interval pacing targets.',
    ],
    impactFactors: [
      'Best recent timed efforts across 5K–Marathon distances',
      'Running economy (stride mechanics, cadence, footwear, neuromuscular strength)',
      'Aerobic durability across longer distances',
      'Course conditions (flat road vs hilly trail, heat, or wind)',
    ],
    interpretationBands: [
      {
        range: '35 – 45',
        label: 'Recreational Base',
        meaning: 'Typical 5K ~27:00–21:50; focus on consistent Zone 2 mileage and strides.',
        tone: 'info',
      },
      {
        range: '46 – 55',
        label: 'Competitive Club',
        meaning: 'Typical 5K ~21:25–18:22; balanced aerobic base plus weekly threshold work.',
        tone: 'ready',
      },
      {
        range: '56+',
        label: 'Advanced / Sub-Elite',
        meaning: 'Typical 5K ≤ 18:05; high aerobic durability and refined race pacing.',
        tone: 'ready',
      },
    ],
    relatedIds: ['vo2-max', 'hr-zones', 'tss'],
  },
  ftp: {
    id: 'ftp',
    shortLabel: 'FTP',
    fullName: 'Functional Threshold Power',
    category: 'performance',
    unit: 'W / W·kg⁻¹',
    aliases: ['functional threshold power', 'watts per kg', 'w/kg', 'cycling threshold'],
    briefSummary:
      'The highest average cycling power (in watts, and W/kg) you can sustain for roughly one hour without rapid lactate buildup.',
    briefImpacts:
      'Consistent aerobic riding, sweet-spot and threshold intervals, recovery quality, and power-to-weight ratio (W/kg).',
    briefRelevance:
      'Anchors all 7 cycling power zones and ensures accurate cycling TSS and pacing targets on climbs and time trials.',
    detailedExplanation: [
      'Functional Threshold Power (FTP) approximates your maximal lactate steady state on the bike. It is commonly estimated as ~95% of a 20-minute time-trial effort (preceded by a 5-minute anaerobic blowout) or modeled from your multi-duration power curve.',
      'Raw watts govern speed on flat roads where aerodynamic drag dominates, whereas watts per kilogram (W/kg) determines climbing speed against gravity (note that W/kg benchmarks vary across biological sex and age cohorts). Keeping FTP current ensures your power zones and daily TSS scores stay calibrated.',
    ],
    impactFactors: [
      'Aerobic base volume and threshold / sweet-spot interval blocks',
      'Freshness and fueling during 20-minute or ramp benchmark efforts',
      'Body weight (directly impacts W/kg on climbs)',
      'Indoor vs outdoor cooling and power-meter calibration',
    ],
    interpretationBands: [
      {
        range: '2.0 – 3.0 W/kg',
        label: 'Endurance Fitness',
        meaning:
          'Solid recreational cycling base (cohort-dependent); prioritize steady Zone 2 rides and cadence.',
        tone: 'info',
      },
      {
        range: '3.0 – 4.0 W/kg',
        label: 'Strong Amateur',
        meaning:
          'Competitive gran fondo and triathlon bike splits with structured threshold blocks.',
        tone: 'ready',
      },
      {
        range: '> 4.0 W/kg',
        label: 'Competitive Racer',
        meaning:
          'High sustainable climbing and time-trial output requiring careful load management.',
        tone: 'ready',
      },
    ],
    formulaNote:
      'Estimated FTP ≈ 0.95 × 20-minute TT power (after 5-min blowout); W/kg = FTP (W) ÷ Body Mass (kg).',
    relatedIds: ['np', 'tss', 'vo2-max', 'hr-zones'],
  },
  css: {
    id: 'css',
    shortLabel: 'CSS',
    fullName: 'Critical Swim Speed',
    category: 'performance',
    unit: 'min/100m',
    aliases: ['critical swim speed', 'swim threshold', 'swim pace'],
    briefSummary:
      'Your theoretical aerobic threshold swimming pace per 100m — the fastest pace you can hold continuously without rapid fatigue.',
    briefImpacts:
      'Stroke technique and catch efficiency, aerobic swim volume, pacing discipline, and pool vs open-water conditions.',
    briefRelevance:
      'Sets accurate interval send-offs in the pool and projects realistic 400m, 1500m Olympic, and 1900m 70.3 swim splits.',
    detailedExplanation: [
      'Critical Swim Speed (CSS) is the swimming equivalent of lactate threshold pace. Rather than requiring an exhausting 60-minute swim test, CSS is accurately estimated from maximal 400m and 200m time trials (with 5–10 minutes easy recovery between efforts).',
      'Swimming just around CSS pace builds sustained aerobic race speed without the technical breakdown that often happens during all-out sprints.',
    ],
    impactFactors: [
      'Hydrodynamic body position, breathing rhythm, and catch mechanics',
      'Consistent weekly swim frequency (3+ sessions/week preserves feel for the water)',
      'Structured threshold sets (e.g., 10 × 100m at CSS with short 10–15s rest)',
      'Pool length (25m vs 50m push-offs) and wetsuit buoyancy in open water',
    ],
    interpretationBands: [
      {
        range: 'CSS + 5–10s /100m',
        label: 'Aerobic / Endurance',
        meaning: 'Comfortable continuous pace for long sets and Ironman/70.3 pacing.',
        tone: 'ready',
      },
      {
        range: 'CSS ± 2s /100m',
        label: 'Threshold Development',
        meaning: 'Target pace for main sets that raise sustainable race speed.',
        tone: 'info',
      },
      {
        range: 'Faster than CSS − 4s',
        label: 'VO2 / Speed Work',
        meaning: 'High-intensity short repeats requiring longer rest intervals.',
        tone: 'caution',
      },
    ],
    formulaNote:
      'CSS pace (sec/100m) = (T_400m − T_200m) ÷ 2, with T in seconds and 5–10 min rest between trials.',
    relatedIds: ['hr-zones', 'tss', 'vo2-max'],
  },
  np: {
    id: 'np',
    shortLabel: 'NP',
    fullName: 'Normalized Power',
    category: 'performance',
    unit: 'W',
    aliases: ['normalized power', 'variability', 'weighted power'],
    briefSummary:
      'A physiologically weighted average power (watts) that accounts for the extra metabolic cost of surges, climbs, and intervals.',
    briefImpacts:
      'Variable pacing, steep climbs, attacks, sprints, and coasting descents versus steady-state riding.',
    briefRelevance:
      'On hilly or interval rides, NP reflects the real physiological strain on your legs much better than raw average power.',
    detailedExplanation: [
      'Physiological strain increases nonlinearly above threshold: riding 30 minutes at 300W and 30 minutes coasting at 100W averages 200W, yet feels far harder than holding a steady 200W for an hour. Normalized Power solves this by computing a 30-second rolling average (including 0 W coasting, starting after the first 30 seconds), raising each value to the 4th power, averaging, and taking the 4th root.',
      'Comparing NP to Average Power (NP ÷ Avg Power, called the Variability Index) tells you how smoothly you paced a ride — values near 1.00–1.05 indicate steady triathlon/time-trial pacing, while > 1.15 reflects punchy group rides or hilly terrain.',
    ],
    impactFactors: [
      'Frequency and intensity of surges above FTP',
      'Rolling terrain with climbs followed by zero-watt descents',
      'Interval structure and group-ride draft/attack dynamics',
    ],
    interpretationBands: [
      {
        range: 'NP 1.00–1.05× Avg',
        label: 'Steady Pacing',
        meaning: 'Even effort distribution — ideal for endurance rides and triathlon bike legs.',
        tone: 'ready',
      },
      {
        range: 'NP > 1.05–1.15× Avg',
        label: 'Rolling / Tempo',
        meaning: 'Moderate pacing variability from hills or structured intervals.',
        tone: 'info',
      },
      {
        range: 'NP > 1.15× Avg',
        label: 'Stochastic / Punchy',
        meaning: 'High surge cost — muscular fatigue will exceed what raw average watts suggest.',
        tone: 'caution',
      },
    ],
    formulaNote:
      'NP = (mean of (30s rolling average power)^4)^(1/4), including 0 W coasting after the initial 29s window.',
    relatedIds: ['ftp', 'tss', 'hr-zones'],
  },
  'hr-zones': {
    id: 'hr-zones',
    shortLabel: 'Zones (Z1–Z5)',
    fullName: 'Heart Rate & Power Training Zones',
    category: 'performance',
    unit: 'Z1–Z5 / Z1–Z7',
    aliases: ['zone 2', 'z2', 'hr zones', 'power zones', 'time in zones', 'threshold', 'tempo'],
    briefSummary:
      'Intensity brackets anchored to your heart rate or power thresholds, each targeting a specific energy system and adaptation.',
    briefImpacts:
      'Threshold HR or FTP calibration, workout prescription, cardiac drift, heat, and accumulated fatigue.',
    briefRelevance:
      'Spending ~75–85% of endurance time in easy aerobic Z1–Z2 builds mitochondrial density safely while saving Z4–Z5 for targeted gains.',
    detailedExplanation: [
      'Training zones organize exercise intensity so every workout has a clear physiological purpose. Heart-rate zones typically span 5 brackets (Z1 Recovery through Z5 VO2 Max), while cycling power extends to 7 zones to capture anaerobic and neuromuscular sprints.',
      'A common endurance pitfall is drifting into "grey zone" moderate intensity (high Z2 / Z3) on easy days, which adds fatigue without unlocking peak threshold gains. Keeping easy days truly in Z1–Z2 protects recovery for key quality sessions.',
    ],
    impactFactors: [
      'Accuracy of your max heart rate, lactate threshold HR, or cycling FTP',
      'Heat, humidity, and dehydration (cause heart rate to drift upward at the same pace)',
      'Cumulative fatigue (can suppress peak heart rate while raising perceived effort)',
    ],
    interpretationBands: [
      {
        range: 'Z1 – Z2',
        label: 'Recovery & Aerobic Base',
        meaning:
          'Conversational pace; builds capillary density, fat oxidation, and aerobic durability with minimal fatigue.',
        tone: 'ready',
      },
      {
        range: 'Z3',
        label: 'Tempo / Aerobic Power',
        meaning:
          'Comfortably hard sustained effort; useful for marathon/70.3 specificity in controlled doses.',
        tone: 'info',
      },
      {
        range: 'Z4',
        label: 'Lactate Threshold',
        meaning:
          'Hard sustainable effort (~40–60 min race pace); raises the ceiling you can hold before lactate spikes.',
        tone: 'caution',
      },
      {
        range: 'Z5 (Power Z5–Z7)',
        label: 'VO2 Max & Anaerobic',
        meaning: 'Short, maximal intervals that expand peak aerobic power; high recovery cost.',
        tone: 'rest',
      },
    ],
    relatedIds: ['vo2-max', 'ftp', 'tss', 'aerobic-te'],
  },
  'aerobic-te': {
    id: 'aerobic-te',
    shortLabel: 'Aerobic TE',
    fullName: 'Aerobic Training Effect',
    category: 'performance',
    unit: '0.0 – 5.0',
    aliases: ['te', 'training effect', 'epoc', 'aerobic te'],
    briefSummary:
      'A 0.0–5.0 score estimating how strongly a single workout stimulated aerobic cardiovascular adaptation.',
    briefImpacts:
      'Time spent at elevated heart rates, peak excess post-exercise oxygen consumption (EPOC), and your current fitness level.',
    briefRelevance:
      '2.0–2.9 maintains fitness, 3.0–3.9 improves aerobic capacity, 4.0–4.9 is highly improving, and 5.0 flags overreaching demand.',
    detailedExplanation: [
      'Aerobic Training Effect (TE) translates heart-rate kinetics and estimated EPOC during an activity into a 0.0–5.0 impact score calibrated to your existing fitness. The same 45-minute run might score 3.8 for a newer runner and 2.4 for a seasoned marathoner.',
      'Aiming for 4.0+ on every workout quickly leads to burnout. Most productive training weeks mix plenty of 2.0–3.2 aerobic maintenance sessions with one or two targeted 3.5–4.5 breakthrough workouts.',
    ],
    impactFactors: [
      'Sustained duration in aerobic and threshold heart-rate zones',
      'Current fitness baseline (higher fitness requires more stimulus for the same TE score)',
      'Cardiac drift from heat, terrain, or accumulated fatigue',
    ],
    interpretationBands: [
      {
        range: '0.0 – 0.9',
        label: 'No Benefit',
        meaning: 'Very short or ultra-low-intensity movement with negligible aerobic stimulus.',
        tone: 'neutral',
      },
      {
        range: '1.0 – 1.9',
        label: 'Minor / Recovery',
        meaning: 'Restorative movement promoting circulation without adding fatigue.',
        tone: 'neutral',
      },
      {
        range: '2.0 – 2.9',
        label: 'Maintaining',
        meaning: 'Preserves aerobic base — ideal for easy mid-week sessions and taper.',
        tone: 'ready',
      },
      {
        range: '3.0 – 3.9',
        label: 'Improving',
        meaning: 'Productive aerobic stimulus that builds endurance with manageable recovery.',
        tone: 'info',
      },
      {
        range: '4.0 – 4.9',
        label: 'Highly Improving',
        meaning: 'Strong breakthrough load — follow with 1–2 easy or rest days.',
        tone: 'caution',
      },
      {
        range: '5.0',
        label: 'Overreaching',
        meaning: 'Extreme acute strain requiring extended recovery before the next hard session.',
        tone: 'rest',
      },
    ],
    relatedIds: ['tss', 'hr-zones', 'vo2-max', 'atl'],
  },
} as const satisfies Record<GlossaryTermId, GlossaryEntry>;

/** Authoritative sports-science glossary entries used across popovers and the Glossary page. */
export const GLOSSARY_ENTRIES: readonly GlossaryEntry[] = Object.values(GLOSSARY_RECORD);

/** O(1) lookup map from GlossaryTermId to its full GlossaryEntry. */
export const GLOSSARY_MAP: ReadonlyMap<GlossaryTermId, GlossaryEntry> = new Map(
  GLOSSARY_ENTRIES.map((entry) => [entry.id, entry]),
);
