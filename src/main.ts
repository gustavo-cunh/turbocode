import '@fontsource-variable/geist'
import '@fontsource-variable/jetbrains-mono'
import './stores/theme.svelte'
import { mount } from 'svelte'
import App from './App.svelte'
import './ui/app.css'

export default mount(App, { target: document.getElementById('app')! })
